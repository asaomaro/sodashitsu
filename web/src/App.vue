<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, shallowRef, watch } from 'vue';
import WorkspaceSession from './components/WorkspaceSession.vue';
import { Client, type Phase } from './client';
import { MachineClient, MachineRequestError } from './machine-client';
import { scopeMatches, type MachineCatalog, type MachinePacket, type MachineRow } from './machine-model';
import { MachineRecovery, MachineTransport } from './machine-scope';
import type { UUID } from './protocol';

interface RemoteView {
  readonly transport: MachineTransport;
  readonly label: string;
}

const workspace = ref<InstanceType<typeof WorkspaceSession>>();
const remote = shallowRef<RemoteView | null>(null);
const catalog = shallowRef<MachineCatalog | null>(null);
const phase = ref<Phase>('connecting');
const open = ref(false);
const chosen = ref('');
const switching = ref(false);
const disconnected = ref(false);
const problem = ref('');
const management = new MachineClient();
let monitor: Client | null = null;
let opening: AbortController | null = null;
let monitorObserved = false;
let disposed = false;
const recovery = new MachineRecovery(restoreBinding, needsRestore);
const row = (id: UUID) => catalog.value?.machines.find(machine => machine.id === id);
const machineName = computed(() => {
  if (!remote.value) return 'このPC';
  return row(remote.value.transport.identity.machine_id)?.label ?? remote.value.label;
});
const viewKey = computed(() => remote.value?.transport.identity.scope_id ?? 'local');
const controlsBlocked = computed(() => open.value || switching.value || disconnected.value);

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
  current.transport.suspend();
  disconnected.value = true;
}

function receiveMachines(packet: MachinePacket): void {
  if (packet.kind !== 'catalog') return;
  catalog.value = packet.catalog;
  const current = remote.value;
  if (!current || switching.value) return;
  const identity = current.transport.identity;
  const machine = row(identity.machine_id);
  if (!packet.catalog || packet.catalog.runtime_id !== identity.runtime_id || !machine ||
    machine.profile_generation !== identity.profile_generation || machine.peer_instance_id !== identity.peer_instance_id ||
    machine.status !== 'online') {
    opening?.abort();
    suspend();
    return;
  }
  if (current.transport.connection !== machine.connection_id) {
    suspend();
    void restore();
  }
}

function resetMachines(): void {
  monitorObserved = false;
  catalog.value = null;
  opening?.abort();
  suspend();
}

function startMonitor(): void {
  if (monitor) return;
  const observer = new Client({
    machineMonitor: true,
    machines: packet => {
      if (monitor !== observer) return;
      if (packet.kind === 'catalog') monitorObserved = packet.catalog !== null;
      receiveMachines(packet);
    },
    machinesReset: () => { if (monitor === observer) resetMachines(); },
    phase: value => {
      if (monitor !== observer) return;
      phase.value = value;
      if (value === 'auth_required') void returnLocal(false);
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
    disconnected.value = false;
    problem.value = '';
    workspace.value?.resume();
  } catch (error) {
    if (!controller.signal.aborted && remote.value === current) problem.value = describe(error);
  } finally {
    if (opening === controller) opening = null;
  }
}

async function selectMachine(machine: MachineRow): Promise<void> {
  const source = catalog.value;
  const previous = workspace.value;
  if (!source || !previous || phase.value !== 'ready' || switching.value || opening || machine.status !== 'online') return;
  if (!previous.canLeave()) {
    problem.value = '開いている操作や変更を確認してから接続先を切り替えてください。';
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
      !scopeMatches(scope, current.runtime_id, matchingRow) || workspace.value !== previous || !previous.canLeave()) return;
    const old = remote.value;
    if (scope.scope_id === old?.transport.identity.scope_id) {
      if (old.transport.rebind(scope)) {
        disconnected.value = false;
        workspace.value?.resume();
      }
      open.value = false;
      return;
    }
    old?.transport.dispose();
    startMonitor();
    await previous.retire();
    if (disposed) return;
    const transport = new MachineTransport(scope);
    const latest = catalog.value;
    const latestRow = row(machine.id);
    const currentScope = monitorObserved && !controller.signal.aborted && !!latest && !!latestRow &&
      scopeMatches(scope, latest.runtime_id, latestRow);
    if (!currentScope) transport.suspend();
    remote.value = { transport, label: matchingRow.label };
    disconnected.value = !currentScope;
    problem.value = '';
    open.value = false;
  } catch (error) {
    if (!controller.signal.aborted) problem.value = describe(error);
  } finally {
    if (opening === controller) opening = null;
    switching.value = false;
    if (remote.value && monitor?.phase === 'auth_required') void returnLocal(false);
    else if (remote.value && disconnected.value && monitorObserved) void restore();
  }
}

async function returnLocal(check = true): Promise<void> {
  const previous = workspace.value;
  if (!remote.value || switching.value || !previous) return;
  if (check && !previous.canLeave()) {
    problem.value = '開いている操作や変更を確認してからこのPCへ戻ってください。';
    return;
  }
  switching.value = true;
  opening?.abort();
  remote.value.transport.dispose();
  await previous.retire();
  stopMonitor();
  if (!disposed) {
    catalog.value = null;
    remote.value = null;
    phase.value = 'connecting';
    disconnected.value = false;
    problem.value = '';
    open.value = false;
  }
  switching.value = false;
}

async function logout(): Promise<void> {
  const observer = monitor;
  if (!observer) return;
  try {
    await observer.logout();
    await returnLocal(false);
  } catch (error) {
    if (monitor === observer) problem.value = describe(error);
  }
}

function workspacePhase(value: Phase): void {
  if (remote.value || switching.value) return;
  phase.value = value;
  if (value === 'auth_required') {
    open.value = false;
    problem.value = '';
    resetMachines();
  }
}

function toggle(): void {
  open.value = !open.value;
  chosen.value = remote.value?.transport.identity.machine_id ?? '';
  if (open.value && !remote.value) catalog.value = null;
  if (!open.value) {
    problem.value = '';
    void nextTick(() => document.querySelector<HTMLElement>('[data-machine-picker]')?.focus());
  }
}

function select(): void {
  if (!chosen.value) { void returnLocal(); return; }
  const machine = row(chosen.value);
  if (machine && machine.status === 'online') void selectMachine(machine);
}

watch([open, workspace, remote], () => {
  if (!remote.value) workspace.value?.setMachineOverview(open.value);
}, { flush: 'post' });
watch(open, async value => {
  if (!value) return;
  await nextTick();
  document.getElementById('machine-choice')?.focus();
});
onBeforeUnmount(() => {
  disposed = true;
  opening?.abort();
  remote.value?.transport.dispose();
  stopMonitor();
});
</script>

<template>
  <WorkspaceSession
    :key="viewKey"
    ref="workspace"
    :environment="remote?.transport.environment"
    :capabilities="remote?.transport.identity.capabilities"
    :controls-blocked="controlsBlocked"
    @phase="workspacePhase"
    @machines="packet => { if (!remote) receiveMachines(packet); }"
    @machines-reset="() => { if (!remote && !switching) resetMachines(); }"
    @logout="logout"
    @reconnect="restore"
  >
    <template #machines="{ disabled }">
      <button type="button" class="quiet" data-machine-picker :aria-expanded="open"
        :disabled="disabled || switching || (!remote && phase !== 'ready')" @click="toggle">
        接続先 · {{ machineName }}
      </button>
    </template>
  </WorkspaceSession>
  <div v-if="open" class="machine-picker" @keydown.esc.stop="toggle">
    <label for="machine-choice">接続先</label>
    <select id="machine-choice" v-model="chosen" :disabled="switching">
      <option value="">このPC</option>
      <option v-for="machine in catalog?.machines ?? []" :key="machine.id" :value="machine.id"
        :disabled="machine.status !== 'online'">{{ machine.label }}</option>
    </select>
    <button type="button" :disabled="switching || (chosen !== '' && row(chosen)?.status !== 'online')"
      @click="select">切り替える</button>
    <button type="button" class="quiet" @click="toggle">閉じる</button>
  </div>
  <p v-if="problem" role="alert">{{ problem }}</p>
</template>
