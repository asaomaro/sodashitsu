<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, shallowRef, watch } from 'vue';
import WorkspaceSession from './components/WorkspaceSession.vue';
import MachinePicker from './components/MachinePicker.vue';
import MachineManager from './components/MachineManager.vue';
import MachineOperatorRequests from './components/MachineOperatorRequests.vue';
import { Client, type Phase, type PreviewController } from './client';
import type { ForkNoticeView } from './fork-messages';
import { GraphLimitDisplay, type GraphLimitNotice, type GraphLimitNoticeRow } from './graph-limit-notice';
import { MachineClient, MachineRequestError } from './machine-client';
import { coversProtection, DeferredOperations, machineDestination, type DeferredOperation, type WorkspaceProtection } from './machine-leave';
import { scopeMatches, type MachineCapability, type MachineCatalog, type MachineIntent, type MachinePacket, type MachineRow } from './machine-model';
import { machineOperationFinished, MachineOperations, type MachineOperation } from './machine-operations';
import { MachineRecovery, MachineTransport } from './machine-scope';
import type { OperatorLocation, OperatorSelection } from './machine-operator';
import type { UUID } from './protocol';

interface RemoteView {
  readonly transport: MachineTransport;
  readonly label: string;
  readonly workspace: UUID | null;
}

interface Destination { machine: UUID | null; workspace: UUID | null; pane: UUID | null; authority: string | null }
interface Confirmation { destination: Destination; origin: string; protection: WorkspaceProtection; label: string }
interface OperatorScreen { readonly client: Client; readonly generation: number; readonly monitorId: number }
interface OperatorTarget extends OperatorScreen { readonly key: string; readonly selection: OperatorSelection }
interface OperatorDestination { readonly origin: OperatorTarget; readonly location: OperatorLocation }
type SummaryPacket = Extract<MachinePacket, { kind: 'summary' }>;

const workspace = ref<InstanceType<typeof WorkspaceSession>>();
const managerDialog = ref<InstanceType<typeof MachineManager>>();
const remote = shallowRef<RemoteView | null>(null);
const remoteCapabilities = shallowRef<readonly MachineCapability[]>();
const catalog = shallowRef<MachineCatalog | null>(null);
const phase = ref<Phase>('connecting');
const open = ref(false);
const manageOpen = ref(false);
const operatorOpen = ref(false);
const operatorScreen = shallowRef<OperatorScreen | null>(null);
const operatorDestination = shallowRef<OperatorDestination | null>(null);
const localOperatorPane = shallowRef<OperatorLocation | null>(null);
const operatorNavigationError = ref('');
const localForkNoticeResult = shallowRef<ForkNoticeView>();
const graphLimitRows = shallowRef<readonly GraphLimitNoticeRow[]>([]);
const graphLimits = new GraphLimitDisplay(rows => { graphLimitRows.value = rows; });
const chosen = ref('');
const chosenWorkspace = ref('');
let chosenPane: UUID | null = null;
const confirmation = shallowRef<Confirmation | null>(null);
const confirmationRevision = ref(0);
const summaries = shallowRef(new Map<UUID, SummaryPacket>());
const ledger = new DeferredOperations();
const records = shallowRef<readonly DeferredOperation[]>([]);
const switching = ref(false);
const disconnected = ref(false);
const problem = ref('');
const overviewUnavailable = ref(false);
const management = new MachineClient();
const operationRows = shallowRef<readonly MachineOperation[]>([]);
const operations = new MachineOperations(management, () => { operationRows.value = operations.records; });
const moveAfter = new Map<UUID, string>();
let monitor: Client | null = null;
let opening: AbortController | null = null;
let monitorObserved = false;
let operatorMonitorId = 0;
let disposed = false;
let managerEpoch = 0;
let filesOrigin: InstanceType<typeof WorkspaceSession> | undefined;
let expiryTimer: ReturnType<typeof setTimeout> | undefined;
const recovery = new MachineRecovery(restoreBinding, needsRestore);
const row = (id: UUID) => catalog.value?.machines.find(machine => machine.id === id);
const machineName = computed(() => {
  if (!remote.value) return 'このPC';
  return row(remote.value.transport.identity.machine_id)?.label ?? remote.value.label;
});
const viewKey = computed(() => remote.value?.transport.identity.scope_id ?? 'local');
const controlsBlocked = computed(() => open.value || manageOpen.value || operatorOpen.value || switching.value || disconnected.value);

function capturePreviewOperator(view_id: UUID): PreviewController | undefined {
  const screen = operatorScreen.value, transport = remote.value?.transport;
  const connection_id = transport?.connection;
  if (!screen || !transport || !connection_id) return;
  const identity = transport.identity;
  const current = () => {
    const source = catalog.value, entry = row(identity.machine_id);
    return operatorScreen.value === screen && remote.value?.transport === transport
      && transport.connection === connection_id && !disconnected.value && !!source && !!entry
      && scopeMatches({ ...identity, connection_id }, source.runtime_id, entry);
  };
  if (!current()) return;
  return {
    connection: screen.client.previewConnection(screen.generation), current,
    remote: { machine_id: identity.machine_id, scope_id: identity.scope_id, connection_id, view_id },
  };
}

const operatorTarget = computed<OperatorTarget | null>(() => {
  const current = remote.value, screen = operatorScreen.value, source = catalog.value;
  const workspace_id = workspace.value?.readyWorkspace();
  if (!current || !screen || !source || !workspace_id || switching.value || disconnected.value) return null;
  const { identity, connection } = current.transport;
  const entry = row(identity.machine_id);
  if (!connection || !entry || !identity.capabilities.includes('operator-requests-v1') ||
      !scopeMatches({ ...identity, connection_id: connection }, source.runtime_id, entry)) return null;
  return { ...screen, key: `${identity.scope_id}/${connection}/${workspace_id}/${screen.monitorId}/${screen.generation}`,
    selection: { scope_id: identity.scope_id, connection_id: connection, workspace_id } };
});

function operatorTargetIsCurrent(captured: OperatorTarget): () => boolean {
  return () => {
    const target = operatorTarget.value;
    return target?.key === captured.key && target.client === captured.client;
  };
}

function closeOperatorRequests(): void {
  operatorOpen.value = false;
  void nextTick(() => {
    if (!open.value && !manageOpen.value && document.activeElement === document.body) {
      document.querySelector<HTMLElement>('[data-machine-operator]:not(:disabled)')?.focus();
    }
  });
}

watch(() => operatorTarget.value?.key, () => {
  operatorOpen.value = false;
  if (!operatorDestination.value) return;
  operatorDestination.value = null;
  if (!switching.value && open.value && !chosen.value) {
    chooseWorkspace('');
    confirmation.value = null;
    problem.value = '接続先が変わりました。切替先を選び直してください。';
  }
}, { flush: 'sync' });
const managementReady = computed(() => phase.value === 'ready' && !switching.value);
const workspaceChoices = computed(() => {
  const selected = chosen.value;
  const destination = operatorDestination.value;
  if (!selected && destination && operatorTargetIsCurrent(destination.origin)()) {
    return [{ workspace_id: destination.location.workspace_id, label: '担当ペイン', label_truncated: false }];
  }
  if ((remote.value?.transport.identity.machine_id ?? '') === selected && !disconnected.value) {
    return workspace.value?.workspaceChoices() ?? [];
  }
  return summaries.value.get(selected)?.summary.workspaces ?? [];
});
const confirmationKind = computed(() => {
  const value = confirmation.value?.protection;
  if (!value) return null;
  return value.draft ? (value.operations.length ? 'both' : 'draft') : 'operations';
});
const canChoose = computed(() => {
  if (chosen.value ? phase.value !== 'ready' || row(chosen.value)?.status !== 'online' : !remote.value && phase.value !== 'ready') return false;
  return !chosenWorkspace.value || workspaceChoices.value.some(entry => entry.workspace_id === chosenWorkspace.value);
});

function describe(error: unknown): string {
  const code = error instanceof MachineRequestError ? error.code : 'machine_unavailable';
  return ({
    machine_changed: '接続が変わりました。現在の接続先を確認してください。',
    machine_busy: '処理が混み合っています。',
    authentication_required: '接続元の認証が無効になりました。',
    machine_not_found: '接続先が一覧から削除されました。',
  } as Record<string, string>)[code] ?? '接続先を利用できませんでした。';
}

function suspend(): void {
  const current = remote.value;
  if (!current) return;
  const wasBound = current.transport.connection !== null;
  current.transport.suspend();
  if (wasBound) workspace.value?.suspend();
  disconnected.value = true;
}

function matchesSummary(packet: SummaryPacket): boolean {
  const machine = row(packet.machine_id);
  return machine?.status === 'online' && machine.profile_generation === packet.profile_generation &&
    machine.connection_id === packet.connection_id && machine.peer_instance_id === packet.peer_instance_id;
}

function receiveMachines(packet: MachinePacket): void {
  if (packet.kind === 'summary') {
    if (matchesSummary(packet)) summaries.value = new Map(summaries.value).set(packet.machine_id, packet);
    return;
  }
  if (packet.catalog?.runtime_id !== catalog.value?.runtime_id) summaries.value = new Map();
  catalog.value = packet.catalog;
  if (packet.catalog) overviewUnavailable.value = false;
  summaries.value = new Map([...summaries.value].filter(([, value]) => matchesSummary(value)));
  checkCurrentScope();
}

function checkCurrentScope(): void {
  const current = remote.value, observed = catalog.value;
  if (!current || !observed) return;
  const identity = current.transport.identity;
  const machine = row(identity.machine_id);
  if (observed.runtime_id !== identity.runtime_id || !machine ||
    machine.profile_generation !== identity.profile_generation || machine.peer_instance_id !== identity.peer_instance_id ||
    machine.status !== 'online') {
    suspend();
    return;
  }
  if (current.transport.connection !== machine.connection_id) {
    suspend();
    if (!switching.value) void restore();
  }
}

function resetMachines(): void {
  monitorObserved = false;
  catalog.value = null;
  summaries.value = new Map();
  opening?.abort();
}

function receiveLocalGraphLimit(connection: UUID, notice: GraphLimitNotice): void {
  if (!disposed && !remote.value) graphLimits.receive(connection, notice);
}

function startMonitor(): void {
  if (monitor) return;
  const monitorId = ++operatorMonitorId;
  const observer = new Client({
    machineMonitor: true,
    graphLimit: (connection, notice) => {
      if (!disposed && monitor === observer && remote.value) graphLimits.receive(connection, notice);
    },
    graphLimitRetired: connection => graphLimits.retire(connection),
    machines: packet => {
      if (monitor !== observer) return;
      if (packet.kind === 'catalog') monitorObserved = packet.catalog !== null;
      receiveMachines(packet);
    },
    machinesReset: () => { if (monitor === observer) resetMachines(); },
    phase: value => {
      if (monitor !== observer) return;
      phase.value = value;
      const generation = observer.machineOperatorGeneration;
      operatorScreen.value = generation === null ? null : { client: observer, generation, monitorId };
      if (value === 'auth_required') {
        clearLogin();
        void returnLocal();
      }
    },
    state: () => {}, status: () => {}, render: async () => false, notice: () => {},
  });
  monitor = observer;
  monitorObserved = false;
  observer.setMachineOverview(true);
  void observer.start();
}

function stopMonitor(): void {
  const observer = monitor;
  monitor = null;
  operatorScreen.value = null;
  monitorObserved = false;
  observer?.dispose();
}

function needsRestore(): boolean {
  const transport = remote.value?.transport;
  const latest = transport && row(transport.identity.machine_id);
  return !!transport && !disposed && !switching.value && monitorObserved &&
    latest?.status === 'online' && transport.connection !== latest.connection_id;
}

function restore(): Promise<void> {
  return recovery.request();
}

async function restoreBinding(): Promise<void> {
  const current = remote.value;
  if (!current || switching.value || disposed) return;
  if (!monitorObserved) {
    if (monitor?.phase === 'offline' || monitor?.phase === 'protocol_error') void monitor.start();
    return;
  }
  if (opening) return;
  const identity = current.transport.identity;
  const controller = new AbortController();
  opening = controller;
  try {
    const value = catalog.value;
    if (!value) return;
    const machine = value.machines.find(entry => entry.id === identity.machine_id);
    if (!machine || machine.status !== 'online' || value.runtime_id !== identity.runtime_id ||
      machine.profile_generation !== identity.profile_generation || machine.peer_instance_id !== identity.peer_instance_id) return;
    const scope = await management.open(value.runtime_id, machine, controller.signal);
    const latest = catalog.value;
    const currentRow = latest?.machines.find(entry => entry.id === identity.machine_id);
    if (controller.signal.aborted || remote.value !== current || disposed ||
      (latest && (!currentRow || !scopeMatches(scope, latest.runtime_id, currentRow)))) return;
    if (!current.transport.rebind(scope)) {
      problem.value = '接続先の作業セッションが変わりました。接続先を選び直してください。';
      return;
    }
    remoteCapabilities.value = current.transport.capabilities;
    disconnected.value = false;
    problem.value = '';
    workspace.value?.resume();
  } catch (error) {
    if (!controller.signal.aborted && remote.value === current) problem.value = describe(error);
  } finally {
    if (opening === controller) opening = null;
  }
}

function retainProtection(protection: WorkspaceProtection): boolean {
  const retained = ledger.remember(remote.value?.transport.identity.machine_id ?? null, protection.operations);
  refreshLedger();
  if (retained) return true;
  problem.value = '保留した操作が上限に達しました。保留期限が過ぎてから切り替えてください。';
  return false;
}

function confirmProtection(destination: Destination, approved?: WorkspaceProtection): WorkspaceProtection | null {
  const protection = workspace.value?.protection();
  if (!protection?.canSwitch) {
    problem.value = '開いている操作を確認してから切り替えてください。';
    return null;
  }
  if ((protection.draft || protection.operations.length) && (!approved || !coversProtection(approved, protection))) {
    const target = destination.machine ? row(destination.machine)?.label ?? destination.machine.slice(0, 8) : 'このPC';
    const entry = workspaceChoices.value.find(value => value.workspace_id === destination.workspace);
    const selected = entry
      ? (entry.label || entry.workspace_id.slice(0, 8)) + (entry.label_truncated ? '…' : '')
      : destination.workspace?.slice(0, 8) ?? '接続先で選択中のワークスペース';
    confirmation.value = { destination, origin: viewKey.value, protection, label: `${target} · ${selected}` };
    confirmationRevision.value++;
    problem.value = '';
    return null;
  }
  return protection;
}

async function selectMachine(machine: MachineRow, destination: Destination, approved: WorkspaceProtection): Promise<void> {
  const source = catalog.value;
  const previous = workspace.value;
  if (!source || !previous || phase.value !== 'ready' || switching.value || machine.status !== 'online') return;
  if (opening) {
    problem.value = '接続を確認しています。完了後にもう一度切り替えてください。';
    return;
  }
  const controller = new AbortController();
  opening = controller;
  switching.value = true;
  try {
    const scope = await management.open(source.runtime_id, machine, controller.signal);
    const current = catalog.value;
    const matchingRow = row(machine.id);
    if (disposed || controller.signal.aborted || !current || !matchingRow ||
      !scopeMatches(scope, current.runtime_id, matchingRow) || workspace.value !== previous || !canChoose.value) {
      if (!disposed) problem.value = describe(new MachineRequestError('machine_changed'));
      return;
    }
    const protection = confirmProtection(destination, approved);
    if (!protection) return;
    const old = remote.value;
    if (scope.scope_id === old?.transport.identity.scope_id) {
      if (!old.transport.rebind(scope)) throw new MachineRequestError('machine_changed');
      remoteCapabilities.value = old.transport.capabilities;
      disconnected.value = false;
      workspace.value?.resume();
      // Wait for the workspace to resume before changing its pane.
      if (destination.workspace && destination.workspace !== previous.activeWorkspace()) {
        problem.value = '接続を復旧しました。ワークスペースをもう一度選んでください。';
        confirmation.value = null;
        return;
      }
      finishPicker();
      return;
    }
    if (!retainProtection(protection)) return;
    old?.transport.dispose();
    startMonitor();
    await previous.retire();
    if (disposed) return;
    const transport = new MachineTransport(scope);
    const initialCapabilities = transport.capabilities;
    const latest = catalog.value;
    const latestRow = row(machine.id);
    const currentScope = monitorObserved && !controller.signal.aborted && !!latest && !!latestRow &&
      scopeMatches(scope, latest.runtime_id, latestRow);
    if (!currentScope) transport.suspend();
    remote.value = { transport, label: matchingRow.label, workspace: destination.workspace };
    remoteCapabilities.value = initialCapabilities;
    monitor?.enableGraphLimitNotices();
    disconnected.value = !currentScope;
    finishPicker();
  } catch (error) {
    if (!controller.signal.aborted) problem.value = describe(error);
  } finally {
    if (opening === controller) opening = null;
    switching.value = false;
    if (remote.value && monitor?.phase === 'auth_required') void returnLocal();
    else checkCurrentScope();
  }
}

async function returnLocal(location?: OperatorLocation): Promise<void> {
  const previous = workspace.value;
  if (!remote.value || switching.value || !previous) return;
  switching.value = true;
  opening?.abort();
  remote.value.transport.dispose();
  await previous.retire();
  stopMonitor();
  if (!disposed) {
    localOperatorPane.value = location ?? null;
    catalog.value = null;
    summaries.value = new Map();
    remote.value = null;
    remoteCapabilities.value = undefined;
    phase.value = 'connecting';
    disconnected.value = false;
    finishPicker();
  }
  switching.value = false;
}

async function logout(): Promise<void> {
  const observer = monitor;
  if (!observer) return;
  try {
    await observer.logout();
    clearLogin();
    await returnLocal();
  } catch (error) {
    if (monitor === observer) problem.value = describe(error);
  }
}

function workspacePhase(value: Phase): void {
  if (remote.value) return;
  phase.value = value;
  if (value === 'auth_required') {
    clearLogin();
    resetMachines();
  }
}

function clearLedger(): void {
  ledger.clear();
  refreshLedger();
}

function clearLogin(): void {
  clearLedger();
  localForkNoticeResult.value = undefined;
  overviewUnavailable.value = false;
  operations.clear();
  moveAfter.clear();
  managerEpoch++;
  manageOpen.value = false;
  localOperatorPane.value = null;
  finishPicker();
}

function refreshLedger(): void {
  clearTimeout(expiryTimer);
  records.value = ledger.records;
  if (!records.value.length) return;
  const deadline = Math.min(...records.value.map(record => record.expires));
  expiryTimer = setTimeout(refreshLedger, Math.max(1, Math.ceil(deadline - performance.now())));
}

function showPicker(fromFiles = false): void {
  if (open.value || manageOpen.value || operatorOpen.value || switching.value) return;
  operatorNavigationError.value = '';
  filesOrigin = fromFiles ? workspace.value : undefined;
  chosen.value = remote.value?.transport.identity.machine_id ?? '';
  chosenWorkspace.value = disconnected.value ? '' : workspace.value?.activeWorkspace() ?? '';
  chosenPane = null;
  if (!remote.value) {
    catalog.value = null;
    summaries.value = new Map();
    overviewUnavailable.value = false;
  }
  refreshLedger();
  open.value = true;
}

function showManager(): void {
  if (open.value || manageOpen.value || operatorOpen.value || switching.value) return;
  if (!remote.value) { catalog.value = null; overviewUnavailable.value = false; }
  managerEpoch++;
  manageOpen.value = true;
}

function retryOverview(): void {
  if (remote.value || !open.value && !manageOpen.value) return;
  overviewUnavailable.value = false;
  workspace.value?.retryMachineOverview();
}

function closeManager(): void {
  managerEpoch++;
  manageOpen.value = false;
  void nextTick(() => {
    if (!manageOpen.value && !open.value && document.activeElement === document.body) {
      document.querySelector<HTMLElement>('[data-machine-manager]:not(:disabled)')?.focus();
    }
  });
}

function changeMachine(intent: MachineIntent, label: string, goLocal: boolean, report: (error: string) => void): void {
  if (!manageOpen.value || !managementReady.value || intent.runtime_id !== catalog.value?.runtime_id ||
    intent.expected_revision !== catalog.value.revision) {
    report('接続元の一覧が変わりました。接続先を選び直してください。');
    return;
  }
  if (!operations.change(intent, label)) {
    report('確認中の操作があります。操作結果を確認してからやり直してください。');
    return;
  }
  if (goLocal && (intent.change.kind === 'disable' || intent.change.kind === 'remove') &&
    intent.change.machine_id === remote.value?.transport.identity.machine_id) {
    moveAfter.set(intent.operation_id, viewKey.value);
  }
}

function observeMachine(id: UUID, cancel: boolean): void {
  if (!manageOpen.value || !managementReady.value) return;
  if (cancel) { operations.cancel(id); return; }
  const epoch = managerEpoch;
  operations.status(id, operation => {
    if (epoch === managerEpoch) returnAfterReceipt(operation);
  });
}

function pruneReturns(): void {
  for (const [id, origin] of moveAfter) {
    const operation = operationRows.value.find(value => value.reference.operation_id === id);
    if (origin !== viewKey.value || !operation ||
      operation.accepted === false || operation.error === 'machine_not_found' ||
      operation.error === 'machine_changed' || operation.error === 'authentication_required' ||
      machineOperationFinished(operation.record) && operation.record?.status !== 'succeeded') moveAfter.delete(id);
  }
}

function returnAfterReceipt(operation: MachineOperation): void {
  const id = operation.reference.operation_id, origin = moveAfter.get(id);
  if (!origin || origin !== viewKey.value || !manageOpen.value || !managementReady.value ||
    !managerDialog.value?.canReturn() || open.value || !workspace.value?.protection().canSwitch ||
    operation.record?.status !== 'succeeded' || operation.machine !== remote.value?.transport.identity.machine_id) return;
  moveAfter.delete(id);
  closeManager();
  showPicker();
  chooseMachine('');
  void nextTick(() => { if (open.value && viewKey.value === origin && !chosen.value) void select(); });
}

function finishPicker(): void {
  const visible = open.value;
  filesOrigin = undefined;
  confirmation.value = null;
  operatorDestination.value = null;
  problem.value = '';
  open.value = false;
  if (visible) void nextTick(() => {
    if (!open.value && document.activeElement === document.body) document.querySelector<HTMLElement>('[data-machine-picker]:not(:disabled)')?.focus();
  });
}

function cancelPicker(): void {
  if (confirmation.value) {
    confirmation.value = null;
    problem.value = '';
    return;
  }
  const origin = filesOrigin;
  finishPicker();
  if (origin && workspace.value === origin) void nextTick(() => {
    if (!open.value && workspace.value === origin) origin.reopenFiles();
  });
}

function chooseMachine(id: string): void {
  chosen.value = id;
  chooseWorkspace('');
  problem.value = '';
}

function chooseWorkspace(id: string): void {
  const location = operatorDestination.value?.location;
  if (id !== location?.workspace_id) operatorDestination.value = null;
  chosenWorkspace.value = id;
  chosenPane = location && id === location.workspace_id ? location.pane_id : null;
}

async function openOperatorLocation(location: OperatorLocation): Promise<void> {
  const origin = operatorTarget.value;
  if (!operatorOpen.value || !origin) return;
  operatorOpen.value = false;
  await nextTick();
  if (!operatorTargetIsCurrent(origin)() || open.value || manageOpen.value) return;
  showPicker();
  chooseMachine('');
  operatorDestination.value = { origin, location };
  chooseWorkspace(location.workspace_id);
  await select();
}

async function navigateWorkspace(id: UUID, pane: UUID): Promise<void> {
  if (!workspace.value || open.value || switching.value || disconnected.value) return;
  const protection = workspace.value.protection();
  if (!protection.canSwitch) return;
  if (protection.draft || protection.operations.length) {
    showPicker();
    chosenWorkspace.value = id;
    chosenPane = pane;
    await select();
  } else {
    await workspace.value.selectWorkspace(id, false, pane, true);
  }
}

async function select(): Promise<void> {
  if (switching.value || !canChoose.value) return;
  const previous = workspace.value;
  if (!previous) return;
  const destination = {
    machine: chosen.value || null, workspace: chosenWorkspace.value || null, pane: chosenPane,
    authority: machineDestination(catalog.value, row(chosen.value)),
  };
  const approved = confirmation.value;
  if (approved && (approved.origin !== viewKey.value || destination.machine !== approved.destination.machine ||
    destination.workspace !== approved.destination.workspace || destination.pane !== approved.destination.pane ||
    destination.authority !== approved.destination.authority)) {
    confirmation.value = null;
    problem.value = '接続先が変わりました。選択内容を確認してください。';
    return;
  }
  const same = destination.machine === (remote.value?.transport.identity.machine_id ?? null) && !disconnected.value;
  if (same && (!destination.workspace || destination.workspace === previous.activeWorkspace())) {
    cancelPicker();
    return;
  }
  const protection = confirmProtection(destination, approved?.protection);
  if (!protection) return;
  if (same && destination.workspace) {
    if (!retainProtection(protection)) return;
    switching.value = true;
    try {
      if (await previous.selectWorkspace(destination.workspace, protection.draft, destination.pane)) finishPicker();
      else problem.value = 'ワークスペースを開けませんでした。一覧を確認してください。';
    } finally {
      switching.value = false;
      if (remote.value && monitor?.phase === 'auth_required') void returnLocal();
      else checkCurrentScope();
    }
  } else if (!destination.machine) {
    if (retainProtection(protection)) {
      const requested = operatorDestination.value?.location;
      await returnLocal(requested && requested.workspace_id === destination.workspace &&
        requested.pane_id === destination.pane ? requested : undefined);
    }
  } else {
    const machine = row(destination.machine);
    if (machine) await selectMachine(machine, destination, protection);
  }
}

watch([open, manageOpen, workspace, remote], () => {
  if (!remote.value) workspace.value?.setMachineOverview(open.value || manageOpen.value);
}, { flush: 'post' });
watch([operationRows, viewKey], pruneReturns);
watch(viewKey, () => graphLimits.clear(), { flush: 'sync' });
watch([phase, remote, workspace, localOperatorPane], async ([state, view, session, location]) => {
  if (state !== 'ready' || view || !session || !location) return;
  localOperatorPane.value = null;
  if (!await session.selectWorkspace(location.workspace_id, false, location.pane_id, true) &&
      workspace.value === session && !remote.value && phase.value === 'ready') {
    operatorNavigationError.value = '担当ペインを開けませんでした。このPCのワークスペースを確認してください。';
  }
}, { flush: 'post' });
onBeforeUnmount(() => {
  disposed = true;
  clearTimeout(expiryTimer);
  moveAfter.clear();
  opening?.abort();
  remote.value?.transport.dispose();
  stopMonitor();
  graphLimits.clear();
  operations.clear();
});
</script>

<template>
  <WorkspaceSession
    :key="viewKey"
    ref="workspace"
    :environment="remote?.transport.environment"
    :workspace="remote?.workspace"
    :capabilities="remoteCapabilities"
    :preview-operator="capturePreviewOperator"
    :preview-machine="remote?.transport.identity.machine_id"
    :controls-blocked="controlsBlocked"
    :local-fork-notice-result="localForkNoticeResult"
    :graph-limit-notices="graphLimitRows"
    @graph-limit="receiveLocalGraphLimit"
    @graph-limit-retired="connection => graphLimits.retire(connection)"
    @local-fork-notice-retired="result => { if (!disposed && !remote) localForkNoticeResult = result; }"
    @dismiss-local-fork-notice="localForkNoticeResult = undefined"
    @phase="workspacePhase"
    @machines="packet => { if (!remote) receiveMachines(packet); }"
    @machines-reset="() => { if (!remote && !switching) resetMachines(); }"
    @machines-unavailable="overviewUnavailable = true"
    @logout="logout"
    @reconnect="restore"
    @choose-machine="showPicker(true)"
    @navigate-workspace="navigateWorkspace"
  >
    <template #machines="{ disabled }">
      <button type="button" class="quiet" data-machine-picker :aria-expanded="open"
        :disabled="disabled || manageOpen || switching || (!remote && phase !== 'ready')" @click="showPicker()">
        接続先 · {{ machineName }}
      </button>
      <button type="button" class="quiet" data-machine-manager :aria-expanded="manageOpen"
        :disabled="disabled || open || switching || phase !== 'ready'" @click="showManager">
        接続先の管理
      </button>
      <button v-if="operatorTarget" type="button" class="quiet" data-machine-operator :aria-expanded="operatorOpen"
        :disabled="disabled || controlsBlocked" @click="operatorOpen = true">担当依頼</button>
      <span v-if="disconnected && !open" role="status">{{ problem || '接続先との通信が途切れました。' }}</span>
      <span v-if="operatorNavigationError" role="status">{{ operatorNavigationError }}</span>
      <button v-if="disconnected && !open" type="button" class="quiet" :disabled="disabled || switching"
        @click="showPicker(); chooseMachine('')">このPCへ戻る</button>
    </template>
  </WorkspaceSession>
  <MachineOperatorRequests v-if="operatorTarget" :key="operatorTarget.key" :open="operatorOpen"
    :client="operatorTarget.client" :generation="operatorTarget.generation" :selection="operatorTarget.selection"
    :machine="machineName" :current="operatorTargetIsCurrent(operatorTarget)" @close="closeOperatorRequests"
    @open-location="openOperatorLocation" />
  <MachinePicker :open="open" :machines="catalog?.machines ?? []" :workspaces="workspaceChoices"
    :machine="chosen" :workspace="chosenWorkspace" :current-label="machineName" :ready="canChoose"
    :busy="switching" :error="problem" :confirmation="confirmationKind" :confirmation-label="confirmation?.label ?? ''"
    :confirmation-revision="confirmationRevision" :records="records" :overview-unavailable="overviewUnavailable"
    @machine="chooseMachine" @workspace="chooseWorkspace" @confirm="select" @cancel="cancelPicker" @retry="retryOverview" />
  <MachineManager ref="managerDialog" :open="manageOpen" :catalog="catalog" :ready="managementReady"
    :active="remote?.transport.identity.machine_id ?? null" :operations="operationRows" :overview-unavailable="overviewUnavailable" @retry="retryOverview"
    @close="closeManager" @change="changeMachine" @status="id => observeMachine(id, false)"
    @cancel="id => observeMachine(id, true)" />
</template>
