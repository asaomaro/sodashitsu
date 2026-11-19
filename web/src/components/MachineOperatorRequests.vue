<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, shallowRef, watch } from 'vue';
import { OperationError, type Client } from '../client';
import type { OperatorFailure, OperatorLocation, OperatorReceipt, OperatorReference, OperatorRequest,
  OperatorSelection } from '../machine-operator';
import type { UUID } from '../protocol';

const props = defineProps<{
  open: boolean;
  client: Client;
  generation: number;
  selection: OperatorSelection;
  machine: string;
  current: () => boolean;
}>();
const emit = defineEmits<{ close: []; openLocation: [location: OperatorLocation] }>();

const MAX_ROWS = 100;
const MAX_STARTS = 2;
const READ_INTERVAL = 500;
const OBSERVE_MS = 35_000;
const HOLD_RESULT_MS = 10 * 60_000;
const dialog = ref<HTMLDialogElement>();
const heading = ref<HTMLElement>();
const entries = shallowRef<readonly OperatorRequest[]>([]);
const cursor = ref<UUID | null>(null);
const loading = ref(false);
const loaded = ref(false);
const listError = ref('');
const lifetime = new AbortController();

interface ResultDisplay {
  readonly message: string;
  readonly state: 'waiting' | 'settled' | 'unknown';
  readonly retry?: boolean;
  readonly location?: OperatorLocation;
}
interface ResultRow extends ResultDisplay {
  readonly request: OperatorRequest;
  readonly expires: number | null;
}
const results = shallowRef(new Map<UUID, ResultRow>());
let resultExpiry: ReturnType<typeof setTimeout> | undefined;
const rows = computed(() => {
  const listed = new Map(entries.value.map(request => [request.request_id, request]));
  for (const [id, result] of results.value) if (!listed.has(id)) listed.set(id, result.request);
  return [...listed.values()];
});
const starting = computed(() => [...results.value.values()].filter(result => result.state === 'waiting').length);
const replaceable = computed(() => [...results.value.values()].find(result => result.state === 'settled')?.request.request_id);
const hasRoom = computed(() => results.value.size < MAX_ROWS || replaceable.value !== undefined);
const failureMessages: Record<OperatorFailure, string> = {
  engine_unavailable: 'このPCで指定のCLIを起動できません。', project_changed: '依頼の作業先を確認できません。',
  cancelled: '起動の確認が途中で終了しました。', save_failed: 'ペインを保存できませんでした。',
  spawn_failed: 'ペインのCLIを実行できませんでした。', capacity: '起動が混み合っています。',
  internal: '起動処理に失敗しました。',
};

const current = () => !lifetime.signal.aborted && props.current();
const unknown = '起動結果を確認できませんでした。このPCのペインを確認してください。';

async function request<T>(perform: (cancelled: Promise<void>) => Promise<T>, remaining?: number): Promise<T> {
  let cancel!: () => void;
  const cancelled = new Promise<void>(resolve => { cancel = resolve; });
  if (!current()) throw new OperationError('stale_connection');
  lifetime.signal.addEventListener('abort', cancel, { once: true });
  const timer = remaining === undefined ? undefined : setTimeout(cancel, remaining);
  try {
    return await perform(cancelled);
  } finally {
    clearTimeout(timer);
    lifetime.signal.removeEventListener('abort', cancel);
    cancel();
  }
}

function nextRead(ms: number): Promise<void> {
  return new Promise(resolve => {
    if (!current()) { resolve(); return; }
    const done = () => {
      clearTimeout(timer);
      lifetime.signal.removeEventListener('abort', done);
      resolve();
    };
    const timer = setTimeout(done, ms);
    lifetime.signal.addEventListener('abort', done, { once: true });
  });
}

async function list(more = false): Promise<void> {
  if (!current() || loading.value || (more && (!cursor.value || entries.value.length >= MAX_ROWS))) return;
  const after = more ? cursor.value! : undefined;
  listError.value = '';
  loading.value = true;
  try {
    const page = await request(cancelled => props.client.listMachineOperatorRequests(
      props.generation, props.selection, after, cancelled));
    if (!current()) return;
    entries.value = (more ? [...entries.value, ...page.requests] : page.requests).slice(0, MAX_ROWS);
    cursor.value = page.next_after_request_id;
    loaded.value = true;
  } catch {
    if (current()) listError.value = '依頼の一覧を取得できませんでした。';
  } finally {
    loading.value = false;
  }
}

function save(request: OperatorRequest, display: ResultDisplay): void {
  if (!current()) return;
  const next = new Map(results.value);
  const expires = display.state === 'waiting' ? null : performance.now() + HOLD_RESULT_MS;
  next.set(request.request_id, { ...display, request, expires });
  results.value = next;
}

function removeResults(ids: Set<UUID>): void {
  if (ids.size === 0) return;
  // Remove the cached pending rows too. An evicted receipt never reactivates an old row.
  entries.value = entries.value.filter(row => !ids.has(row.request_id));
  results.value = new Map([...results.value].filter(([id]) => !ids.has(id)));
}

watch(results, () => {
  clearTimeout(resultExpiry);
  const expiries = [...results.value.values()].flatMap(result => result.expires === null ? [] : [result.expires]);
  if (!expiries.length || !current()) return;
  resultExpiry = setTimeout(() => {
    const now = performance.now();
    removeResults(new Set([...results.value].filter(([, row]) => row.expires !== null && row.expires <= now)
      .map(([id]) => id)));
  }, Math.max(1, Math.ceil(Math.min(...expiries) - performance.now())));
});

function apply(request: OperatorRequest, receipt: OperatorReceipt): boolean {
  switch (receipt.state) {
    case 'accepted': case 'starting':
      save(request, { state: 'waiting', message: receipt.state === 'accepted' ? '受付済み' : '起動準備中' });
      return false;
    case 'launched': save(request, { state: 'settled', message: 'このPCで起動しました。', location: receipt.location }); return true;
    case 'failed': save(request, { state: 'settled', message: failureMessages[receipt.failure] }); return true;
    case 'unknown': save(request, { state: 'unknown', message: unknown }); return true;
  }
}

async function observe(row: OperatorRequest, reference: OperatorReference, deadline: number): Promise<void> {
  while (current() && performance.now() < deadline) {
    await nextRead(Math.min(READ_INTERVAL, Math.max(0, deadline - performance.now())));
    if (!current() || performance.now() >= deadline) break;
    try {
      const receipt = await request(cancelled => props.client.machineOperatorStatus(props.generation, reference, cancelled),
        Math.max(0, deadline - performance.now()));
      if (!current() || apply(row, receipt)) return;
    } catch (error) {
      if (error instanceof OperationError && ['unauthorized', 'forbidden', 'stale_connection'].includes(error.code)) break;
    }
  }
  save(row, { state: 'unknown', message: unknown });
}

function canLaunch(row: OperatorRequest): boolean {
  const previous = results.value.get(row.request_id);
  return props.open && !loading.value && !listError.value && row.state === 'pending' && entries.value.includes(row) &&
    (!previous || previous.retry === true) && starting.value < MAX_STARTS &&
    (previous !== undefined || hasRoom.value);
}

function openLocation(id: UUID): void {
  const location = results.value.get(id)?.location;
  if (location && current() && props.open) emit('openLocation', location);
}

async function launch(row: OperatorRequest): Promise<void> {
  if (!current() || !canLaunch(row)) return;
  if (!results.value.has(row.request_id) && results.value.size >= MAX_ROWS) {
    const oldest = replaceable.value;
    if (oldest === undefined) return;
    removeResults(new Set([oldest]));
  }
  const reference = { operation_id: crypto.randomUUID(), request_id: row.request_id };
  const deadline = performance.now() + OBSERVE_MS;
  save(row, { state: 'waiting', message: '送信中' });
  try {
    const receipt = await request(cancelled => props.client.launchMachineOperator(props.generation,
      props.selection, reference, cancelled));
    if (!current() || apply(row, receipt)) return;
  } catch (error) {
    if (!current()) return;
    if (!(error instanceof OperationError) || error.code !== 'outcome_unknown') {
      const busy = error instanceof OperationError && error.code === 'work_busy';
      save(row, { state: 'settled', message: busy ? '処理が混み合っています。' : '依頼を受け付けられませんでした。', retry: busy });
      return;
    }
    save(row, { state: 'waiting', message: '操作IDで受付結果を確認中' });
  }
  await observe(row, reference, deadline);
}

watch(() => props.open, async visible => {
  if (!visible) { dialog.value?.close(); return; }
  await nextTick();
  if (!props.open || !current() || !dialog.value?.isConnected) return;
  if (!dialog.value.open) dialog.value.showModal();
  heading.value?.focus();
  if (!loaded.value) void list();
}, { immediate: true });

onBeforeUnmount(() => { lifetime.abort(); clearTimeout(resultExpiry); dialog.value?.close(); });
</script>

<template>
  <dialog ref="dialog" class="operator-dialog" aria-labelledby="operator-dialog-heading" @cancel.prevent="emit('close')">
    <header>
      <h2 ref="heading" id="operator-dialog-heading" tabindex="-1">担当依頼 · {{ machine }}</h2>
      <button type="button" class="quiet" @click="emit('close')">閉じる</button>
    </header>
    <p v-if="loading" role="status">一覧を取得中…</p>
    <p v-else-if="listError" role="alert">{{ listError }}</p>
    <p v-else-if="loaded && !rows.length" role="status">このワークスペースに依頼はありません。</p>
    <p v-if="!hasRoom" role="status">確認中の結果が上限に達しました。このPCのペインを確認してください。</p>
    <ul v-if="rows.length" class="operator-list">
      <li v-for="row in rows" :key="row.request_id" :data-operator-request="row.request_id">
        <div class="operator-request-detail">
          <strong>{{ row.extension }} · {{ row.kind === 'claude' ? 'Claude Code' : 'Codex' }}</strong>
          <code>{{ row.task_file }}</code>
          <span v-if="results.has(row.request_id)" role="status">{{ results.get(row.request_id)?.message }}</span>
          <span v-else-if="row.state === 'rejected'">拒否済み</span>
        </div>
        <button v-if="entries.includes(row) && row.state === 'pending' && (!results.has(row.request_id) || results.get(row.request_id)?.retry)"
          type="button" :disabled="!canLaunch(row)" @click="void launch(row)">このPCで起動</button>
        <button v-if="results.get(row.request_id)?.location" type="button" class="quiet"
          @click="openLocation(row.request_id)">このPCのペインを開く</button>
      </li>
    </ul>
    <footer>
      <button type="button" class="quiet" :disabled="loading" @click="void list()">一覧を更新</button>
      <button v-if="cursor && entries.length < MAX_ROWS" type="button" class="quiet" :disabled="loading"
        @click="void list(true)">続きの依頼</button>
    </footer>
  </dialog>
</template>

<style scoped>
.operator-dialog { width:min(36rem,calc(100vw - 1rem)); max-height:80vh; overflow:auto; box-sizing:border-box; }
.operator-dialog header, .operator-dialog footer { display:flex; align-items:center; justify-content:space-between; gap:.6rem; }
.operator-dialog h2 { margin:0; font-size:1.05rem; overflow-wrap:anywhere; }
.operator-list { padding:0; margin:.8rem 0; list-style:none; }
.operator-list li { display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:.5rem 1rem;
  padding:.6rem 0; border-top:1px solid color-mix(in srgb, currentColor 18%, transparent); }
.operator-request-detail { display:grid; min-width:0; gap:.15rem; overflow-wrap:anywhere; }
.operator-dialog footer { justify-content:flex-start; margin-top:.8rem; }
</style>
