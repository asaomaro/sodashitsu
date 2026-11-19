<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from 'vue';
import type { MachineRow, MachineWorkspace } from '../machine-model';
import type { DeferredOperation } from '../machine-leave';

const props = defineProps<{
  open: boolean;
  machines: readonly MachineRow[];
  workspaces: readonly Pick<MachineWorkspace, 'workspace_id' | 'label' | 'label_truncated'>[];
  machine: string;
  workspace: string;
  currentLabel: string;
  ready: boolean;
  busy: boolean;
  error: string;
  confirmation: 'draft' | 'operations' | 'both' | null;
  confirmationLabel: string;
  confirmationRevision: number;
  overviewUnavailable: boolean;
  records: readonly DeferredOperation[];
}>();
const emit = defineEmits<{
  machine: [id: string];
  workspace: [id: string];
  confirm: [];
  cancel: [];
  retry: [];
}>();

const dialog = ref<HTMLDialogElement>();
const machineInput = ref<HTMLSelectElement>();
const heading = ref<HTMLElement>();
const cancel = ref<HTMLButtonElement>();
const composing = ref(false);
let revision = 0;

const reasons: Record<MachineRow['status'], string> = {
  disabled: '無効', waiting: '待機中', connecting: '接続中', online: '接続済み',
  backoff: '接続に失敗', pausing: '停止処理中', paused: '一時停止中',
  stopping: '接続を終了中', stopped: '未接続',
};

const usable = (element: HTMLElement) =>
  element.tabIndex >= 0 && !element.matches(':disabled') && element.getClientRects().length > 0;

watch(() => props.open, async visible => {
  const change = ++revision;
  if (!visible) {
    composing.value = false;
    dialog.value?.close();
    return;
  }
  await nextTick();
  if (change !== revision || !props.open || !dialog.value?.isConnected) return;
  if (!dialog.value.open) dialog.value.showModal();
  (machineInput.value ?? heading.value)?.focus();
}, { immediate: true });

watch([() => props.confirmation, () => props.confirmationRevision], async ([confirmation]) => {
  if (!props.open) return;
  const change = revision;
  await nextTick();
  if (change === revision && props.open && props.confirmation === confirmation) {
    (confirmation ? cancel.value : machineInput.value)?.focus();
  }
});

function cancelChoosing(): void {
  if (!composing.value && !props.busy) emit('cancel');
}

function submit(): void {
  if (!composing.value && !props.busy && props.ready) emit('confirm');
}

function keyboard(event: KeyboardEvent): void {
  if (event.key === 'Escape' && (event.isComposing || composing.value)) {
    event.preventDefault();
    event.stopPropagation();
    return;
  }
  if (event.key !== 'Tab' || !dialog.value?.open) return;
  const stops = [...dialog.value.querySelectorAll<HTMLElement>('button, select, summary, [tabindex]')].filter(usable);
  const here = stops.indexOf(document.activeElement as HTMLElement);
  if (!stops.length) {
    event.preventDefault();
    heading.value?.focus();
  } else if (event.shiftKey && here <= 0) {
    event.preventDefault();
    stops.at(-1)?.focus();
  } else if (!event.shiftKey && (here < 0 || here === stops.length - 1)) {
    event.preventDefault();
    stops[0]?.focus();
  }
}

onBeforeUnmount(() => { revision++; dialog.value?.close(); });
</script>

<template>
  <dialog ref="dialog" class="machine-picker-dialog" aria-labelledby="machine-picker-title" @cancel.prevent="cancelChoosing"
    @keydown.capture="keyboard" @compositionstart="composing = true" @compositionend="composing = false">
    <form @submit.prevent="submit">
      <h2 id="machine-picker-title" ref="heading" tabindex="-1">接続先を切り替える</h2>
      <p>現在の接続先 {{ currentLabel }}</p>
      <template v-if="!confirmation">
        <label for="machine-choice">接続先</label>
        <select id="machine-choice" ref="machineInput" :value="machine" :disabled="busy"
          @change="emit('machine', ($event.target as HTMLSelectElement).value)">
          <option value="">このPC</option>
          <option v-for="row in machines" :key="row.id" :value="row.id" :disabled="row.status !== 'online'">
            {{ row.label }}{{ row.status === 'online' ? '' : ` · ${reasons[row.status]}` }}
          </option>
        </select>
        <template v-if="workspaces.length || workspace">
          <label for="machine-workspace">ワークスペース</label>
          <select id="machine-workspace" :value="workspace" :disabled="busy"
            @change="emit('workspace', ($event.target as HTMLSelectElement).value)">
            <option value="">接続先の選択を使用</option>
            <option v-if="workspace && !workspaces.some(entry => entry.workspace_id === workspace)" :value="workspace" disabled>
              選択したワークスペースを利用できません
            </option>
            <option v-for="entry in workspaces" :key="entry.workspace_id" :value="entry.workspace_id">
              {{ entry.label || entry.workspace_id.slice(0, 8) }}{{ entry.label_truncated ? '…' : '' }}
            </option>
          </select>
        </template>
      </template>
      <template v-else>
        <p>移動先 {{ confirmationLabel }}</p>
        <p v-if="confirmation === 'draft' || confirmation === 'both'">現在の画面の未保存の変更を破棄します。</p>
        <p v-if="confirmation === 'operations' || confirmation === 'both'">確認できていない操作は、元の接続先と操作IDを保持します。</p>
      </template>
      <p v-if="!ready && !busy && machine && !machines.some(row => row.id === machine && row.status === 'online')" role="status">
        選択した接続先の復旧を待っています。
      </p>
      <p v-if="error" class="error" role="alert">{{ error }}</p>
      <div v-if="overviewUnavailable">
        <p role="status">接続先の一覧を取得できませんでした。</p>
        <button type="button" class="quiet" :disabled="busy" @click="emit('retry')">一覧を再試行</button>
      </div>
      <details v-if="records.length">
        <summary>確認を保留した操作</summary>
        <ul>
          <li v-for="item in records" :key="`${item.machine}/${item.kind}/${item.id}`">
            {{ item.machine === null ? 'このPC' : item.machine.slice(0, 8) }} · {{ item.id }}
          </li>
        </ul>
      </details>
      <div class="dialog-actions">
        <button ref="cancel" type="button" class="quiet" :disabled="busy" @click="cancelChoosing">
          {{ confirmation ? '戻る' : '閉じる' }}
        </button>
        <button type="submit" :disabled="busy || !ready">
          {{ confirmation === 'draft' ? '未保存を破棄して切り替える' :
             confirmation === 'operations' ? '結果確認を保留して切り替える' :
             confirmation === 'both' ? '未保存を破棄し、結果確認を保留して切り替える' : '切り替える' }}
        </button>
      </div>
    </form>
  </dialog>
</template>

<style scoped>
.machine-picker-dialog { max-height: calc(100dvh - 24px); overflow-wrap: anywhere; }
.dialog-actions { flex-wrap: wrap; }
.dialog-actions button { max-width: 100%; white-space: normal; }
</style>
