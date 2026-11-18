<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, shallowRef, watch } from 'vue';
import { machineIntent, type MachineCatalog, type MachineChange, type MachineIntent, type MachineRow } from '../machine-model';
import type { MachineOperation } from '../machine-operations';
import type { UUID } from '../protocol';

const props = defineProps<{
  open: boolean;
  ready: boolean;
  catalog: MachineCatalog | null;
  active: UUID | null;
  operations: readonly MachineOperation[];
  overviewUnavailable: boolean;
}>();
const emit = defineEmits<{
  close: [];
  change: [intent: MachineIntent, label: string, returnToLocal: boolean, report: (error: string) => void];
  status: [id: UUID];
  cancel: [id: UUID];
  retry: [];
}>();

const actions: Record<MachineChange['kind'], string> = {
  add: '追加', replace: '接続設定を変更', rename: '名前を変更', enable: '有効化',
  disable: '無効化', reconnect: '再接続', remove: '削除',
};
const phases: Record<MachineRow['status'], string> = {
  disabled: '無効', waiting: '待機中', connecting: '接続中', online: '接続済み',
  backoff: '接続に失敗', pausing: '停止処理中', paused: '一時停止中', stopping: '接続を終了中', stopped: '未接続',
};
const connectionReasons: Record<NonNullable<MachineRow['error']>, string> = {
  ssh_spawn_failed: 'SSHを起動できませんでした。',
  bridge_rejected: '接続先がブリッジの開始を拒否しました。',
  cleanup_incomplete: '前の接続の終了を確認できませんでした。',
  connection_unavailable: 'SSH接続を確立できませんでした。',
};
const statuses: Record<NonNullable<MachineOperation['record']>['status'], string> = {
  accepted: '受付済み', checking: '確認中', saving: '保存中', publishing: '反映中',
  succeeded: '完了', failed: '失敗', cancelled: '取消済み', unknown: '結果不明',
};
const reasons: Record<string, string> = {
  invalid: '入力内容を確認してください。', machine_invalid: '入力内容を確認してください。',
  changed: '接続先の一覧が更新されました。', machine_changed: '接続元の起動や一覧が変わりました。',
  busy: '処理が混み合っています。', machine_busy: '処理が混み合っています。', rate_limit: '要求が多すぎます。',
  unavailable: '接続先を利用できませんでした。', machine_unavailable: '接続元の状態を確認できませんでした。',
  expired: '操作の確認期限を過ぎました。', machine_not_found: 'この操作の記録が見つかりません。',
  unauthorized: '操作の権限が失効しました。', authentication_required: '接続元の認証が無効になりました。',
  save_unknown: '設定への反映を確認できませんでした。', cleanup_incomplete: '接続の終了を確認できませんでした。',
  machine_outcome_unknown: '要求の結果を確認できませんでした。操作IDを使って照会してください。',
  input_limit: '入力が上限を超えています。',
  origin_or_host_rejected: '現在の画面からの要求が拒否されました。',
};
type Draft = { kind: MachineChange['kind']; row: MachineRow | null; source: MachineCatalog };

const dialog = ref<HTMLDialogElement>();
const heading = ref<HTMLElement>();
const backButton = ref<HTMLButtonElement>();
const nameInput = ref<HTMLInputElement>();
const draft = shallowRef<Draft | null>(null);
const intent = shallowRef<MachineIntent | null>(null);
const label = ref('');
const target = ref('');
const directory = ref('');
const goLocal = ref(false);
const composing = ref(false);
const message = ref('');
let revision = 0;
let draftOpener: HTMLElement | null = null;

const hasName = computed(() => draft.value && ['add', 'replace', 'rename'].includes(draft.value.kind));
const hasTarget = computed(() => draft.value && ['add', 'replace'].includes(draft.value.kind));
const offersLocal = computed(() => !!draft.value?.row && draft.value.row.id === props.active &&
  (draft.value.kind === 'disable' || draft.value.kind === 'remove'));
const matches = (source: MachineCatalog) => props.catalog?.runtime_id === source.runtime_id &&
  props.catalog.revision === source.revision;
const available = computed(() => props.ready && !!props.catalog && (!draft.value || matches(draft.value.source)));
const usable = (element: HTMLElement | null) =>
  !!element?.isConnected && !element.matches(':disabled') && element.getClientRects().length > 0;

function clearDraft(): void {
  draft.value = null; intent.value = null;
  label.value = ''; target.value = ''; directory.value = ''; goLocal.value = false;
}

function begin(kind: MachineChange['kind'], row: MachineRow | null): void {
  if (!props.ready || !props.catalog || draft.value) return;
  draftOpener = document.activeElement as HTMLElement;
  draft.value = { kind, row, source: props.catalog };
  label.value = row?.label ?? '';
  target.value = row?.target ?? '';
  directory.value = row?.remote_state_dir ?? '';
  message.value = '';
  if (hasName.value) {
    const current = draft.value;
    void nextTick(() => { if (props.open && draft.value === current && !intent.value) nameInput.value?.focus(); });
  } else ask();
}

function ask(): void {
  const current = draft.value;
  if (!available.value || composing.value || !current) return;
  const { kind, row, source } = current;
  const details = { label: label.value, target: target.value, remote_state_dir: directory.value };
  let change: MachineChange;
  if (kind === 'add') change = { kind, ...details };
  else if (!row) return;
  else if (kind === 'replace') change = { kind, machine_id: row.id, ...details };
  else if (kind === 'rename') change = { kind, machine_id: row.id, label: label.value };
  else change = { kind, machine_id: row.id };
  try {
    intent.value = machineIntent(source, crypto.randomUUID(), change);
    message.value = '';
    const confirmation = intent.value;
    void nextTick(() => { if (props.open && intent.value === confirmation) backButton.value?.focus(); });
  } catch {
    message.value = '名前・SSHの接続先・状態フォルダの形式を確認してください。';
  }
}

function submit(): void {
  if (!intent.value) { ask(); return; }
  if (!available.value || composing.value) return;
  let error = '';
  emit('change', intent.value, label.value, offersLocal.value && goLocal.value, value => { error = value; });
  if (error) { message.value = error; return; }
  leaveDraft();
}

function leaveDraft(): void {
  const opener = draftOpener;
  clearDraft();
  draftOpener = null;
  message.value = '';
  const version = revision;
  void nextTick(() => {
    if (!props.open || revision !== version || draft.value) return;
    if (usable(opener)) opener?.focus();
    else heading.value?.focus();
  });
}

function goBack(): void {
  if (composing.value) return;
  if (intent.value && hasName.value && available.value) {
    intent.value = null;
    goLocal.value = false;
    message.value = '';
    const current = draft.value;
    void nextTick(() => { if (props.open && draft.value === current && !intent.value) nameInput.value?.focus(); });
  } else if (draft.value) leaveDraft();
  else emit('close');
}

function keyboard(event: KeyboardEvent): void {
  if (event.key === 'Escape' && (event.isComposing || composing.value || event.keyCode === 229)) {
    event.stopPropagation();
    event.preventDefault();
    return;
  }
  if (event.key !== 'Tab' || !dialog.value?.open) return;
  const stops = [...dialog.value.querySelectorAll<HTMLElement>('button, input, [tabindex]')]
    .filter(element => element.tabIndex >= 0 && usable(element));
  const at = stops.indexOf(document.activeElement as HTMLElement);
  if (!stops.length) {
    event.preventDefault();
    heading.value?.focus();
  } else if (event.shiftKey && at <= 0) {
    event.preventDefault();
    stops.at(-1)?.focus();
  } else if (!event.shiftKey && (at < 0 || at === stops.length - 1)) {
    event.preventDefault();
    stops[0]?.focus();
  }
}

watch(() => props.open, async visible => {
  const version = ++revision;
  clearDraft();
  message.value = '';
  composing.value = false;
  if (!visible) { dialog.value?.close(); return; }
  await nextTick();
  if (version !== revision || !props.open || !dialog.value?.isConnected) return;
  if (!dialog.value.open) dialog.value.showModal();
  heading.value?.focus();
});
onBeforeUnmount(() => { revision++; dialog.value?.close(); });
defineExpose({ canReturn: () => props.open && !draft.value });
</script>

<template>
  <dialog ref="dialog" class="machine-manager" aria-labelledby="machine-manager-title"
    @cancel.prevent="goBack" @keydown.capture="keyboard" @keydown.stop @keyup.stop
    @compositionstart="composing = true" @compositionend="composing = false"
    @paste.stop @copy.stop @cut.stop @wheel.stop>
    <div class="extension-header">
      <h2 id="machine-manager-title" ref="heading" tabindex="-1">接続先の管理</h2>
      <button type="button" class="quiet" :disabled="composing" @click="emit('close')">閉じる</button>
    </div>
    <div v-if="overviewUnavailable">
      <p role="status">接続先の一覧を取得できませんでした。</p>
      <button type="button" class="quiet" @click="emit('retry')">一覧を再試行</button>
    </div>
    <p v-else-if="!ready || !catalog" role="status">接続元の一覧を確認しています。</p>
    <p v-if="draft && catalog && !available" role="status">一覧が更新されました。変更する接続先を選び直してください。</p>
    <p v-if="message" class="error" role="alert">{{ message }}</p>
    <template v-if="!draft">
      <button type="button" :disabled="!available" @click="begin('add', null)">接続先を追加</button>
      <ul class="machine-rows">
        <li v-for="row in catalog?.machines ?? []" :key="row.id">
          <h3>{{ row.label }} <small v-if="active === row.id">現在の接続先</small></h3>
          <p>{{ phases[row.status] }} <span v-if="row.error">· {{ connectionReasons[row.error] }}</span></p>
          <p><code>{{ row.target }}</code> · <code>{{ row.remote_state_dir }}</code></p>
          <div class="machine-actions" :aria-label="`${row.label} の操作`" role="group">
            <button type="button" class="quiet" :disabled="!available" @click="begin('rename', row)">名前を変更</button>
            <button type="button" class="quiet" :disabled="!available" @click="begin('replace', row)">接続設定を変更</button>
            <button v-if="row.enabled" type="button" class="quiet" :disabled="!available" @click="begin('reconnect', row)">再接続</button>
            <button type="button" class="quiet" :disabled="!available"
              @click="begin(row.enabled ? 'disable' : 'enable', row)">{{ row.enabled ? '無効化' : '有効化' }}</button>
            <button type="button" class="danger quiet" :disabled="!available" @click="begin('remove', row)">削除</button>
          </div>
        </li>
      </ul>
    </template>
    <form v-else @submit.prevent="submit">
      <h3>{{ actions[draft.kind] }}<span v-if="draft.row"> · {{ draft.row.label }}</span></h3>
      <template v-if="intent">
        <p>{{ label }}<span v-if="hasTarget"> · {{ target }} · {{ directory }}</span></p>
        <label v-if="offersLocal" class="machine-checkbox">
          <input v-model="goLocal" type="checkbox">状態確認で完了を確認したらこのPCへ戻る
        </label>
      </template>
      <template v-else>
        <label v-if="hasName">接続先の名前<input ref="nameInput" v-model="label" required maxlength="128"></label>
        <template v-if="hasTarget">
          <label>SSHの接続先<input v-model="target" required maxlength="512" autocapitalize="off" spellcheck="false"></label>
          <label>接続先の状態フォルダ<input v-model="directory" required maxlength="4096" autocapitalize="off" spellcheck="false"></label>
        </template>
      </template>
      <div class="dialog-actions">
        <button ref="backButton" type="button" class="quiet" @click="goBack">戻る</button>
        <button type="submit" :disabled="!available || composing">
          {{ intent ? (draft.kind === 'add' || draft.kind === 'replace' ? '接続して登録' : actions[draft.kind]) : '確認へ進む' }}
        </button>
      </div>
    </form>
    <section v-if="!draft && operations.length" aria-label="接続先の操作結果">
      <h3>操作結果</h3>
      <ul class="machine-rows">
        <li v-for="operation in operations" :key="operation.reference.operation_id">
          <strong>{{ actions[operation.kind] }} · {{ operation.label }}</strong>
          <p><code>{{ operation.reference.operation_id }}</code></p>
          <p role="status">{{ operation.action ? '応答待ち' : operation.record ? statuses[operation.record.status] :
            operation.accepted === false ? '受付拒否' : '結果不明' }}</p>
          <p v-if="operation.error || operation.record?.error">
            {{ reasons[operation.error ?? operation.record?.error ?? ''] || '操作の結果を確認できませんでした。' }}
          </p>
          <p v-if="operation.record?.cleanup_incomplete">接続の終了を確認できませんでした。</p>
          <div class="machine-actions">
            <button type="button" class="quiet" :disabled="!ready || !!operation.action || operation.accepted === false"
              @click="emit('status', operation.reference.operation_id)">状態を確認</button>
            <button v-if="operation.record?.cancel_allowed && !operation.cancelAttempted" type="button" class="quiet"
              :disabled="!ready || !!operation.action" @click="emit('cancel', operation.reference.operation_id)">操作を取り消す</button>
          </div>
        </li>
      </ul>
    </section>
  </dialog>
</template>

<style scoped>
.machine-manager { width: min(720px, 100vw - 24px); max-height: calc(100dvh - 24px); overflow-wrap: anywhere; }
.machine-rows { list-style: none; padding: 0; }
.machine-rows li { padding: 12px 0; border-bottom: 1px solid var(--border); }
.machine-rows h3 { margin: 0 0 8px; }
.machine-rows small { color: var(--muted); }
.machine-rows p { margin-bottom: 6px; }
.machine-actions, .dialog-actions { display: flex; flex-wrap: wrap; gap: 8px; }
.machine-actions button, .dialog-actions button { white-space: normal; max-width: 100%; }
.machine-checkbox { display: flex; gap: 8px; align-items: center; }
.machine-checkbox input { width: auto; }
</style>
