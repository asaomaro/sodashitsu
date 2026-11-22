<script setup lang="ts">
import { nextTick, ref, useId, watch } from 'vue';
import type { DecisionStatus, Notice, NotificationView } from '../notifications';

const props = defineProps<{
  open: boolean;
  view: NotificationView;
  label: (notice: Notice) => string;
}>();
const emit = defineEmits<{
  close: [];
  openPane: [notice: Notice];
  decide: [notice: Notice, status: DecisionStatus];
}>();
const dialog = ref<HTMLDialogElement>();
const title = useId();
const feedback = {
  changed: '通知の対象が変わりました。',
  disconnected: '接続が切れました。再接続してください。',
  failed: '通知の判断を保存できませんでした。',
} as const;

watch(() => props.open, async open => {
  await nextTick();
  if (props.open !== open || !dialog.value) return;
  if (open && !dialog.value.open) dialog.value.showModal();
  if (!open && dialog.value.open) dialog.value.close();
}, { immediate: true });
</script>

<template>
  <dialog ref="dialog" class="workspace-notifications" :aria-labelledby="title" @cancel.prevent="emit('close')">
    <header>
      <h2 :id="title">通知</h2>
      <button type="button" class="quiet" @click="emit('close')">閉じる</button>
    </header>
    <p v-if="view.phase === 'idle'" role="status">ワークスペースを選択してください。</p>
    <p v-else-if="view.phase === 'loading'" role="status">通知を読み込み中…</p>
    <p v-else-if="view.phase === 'disconnected'" role="status">接続が切れました。再接続してください。</p>
    <p v-else-if="view.phase === 'unavailable'" role="alert">通知を取得できませんでした。再接続してください。</p>
    <template v-else>
      <p v-if="view.feedback" role="alert">{{ feedback[view.feedback] }}</p>
      <p v-if="view.pending" role="status">判断を保存中…</p>
      <p v-if="view.waiting.length === 0 && view.deferred.length === 0" role="status">対応を待っている通知はありません。</p>
      <section v-if="view.waiting.length" aria-label="入力待ち">
        <h3>入力待ち</h3>
        <ul>
          <li v-for="row in view.waiting" :key="row.notice_id" :data-notice-id="row.notice_id">
            <button type="button" class="notification-pane quiet" @click="emit('openPane', row)">{{ label(row) }}</button>
            <div class="notification-actions">
              <button type="button" class="quiet" :disabled="view.pending !== null" @click="emit('decide', row, 'deferred')">先送り</button>
              <button type="button" :disabled="view.pending !== null" @click="emit('decide', row, 'resolved')">対応済み</button>
            </div>
          </li>
        </ul>
      </section>
      <section v-if="view.deferred.length" aria-label="先送りした通知">
        <h3>先送りした通知</h3>
        <ul>
          <li v-for="row in view.deferred" :key="row.notice_id" :data-notice-id="row.notice_id">
            <button type="button" class="notification-pane quiet" @click="emit('openPane', row)">{{ label(row) }}</button>
            <div class="notification-actions">
              <button type="button" :disabled="view.pending !== null" @click="emit('decide', row, 'resolved')">対応済み</button>
            </div>
          </li>
        </ul>
      </section>
    </template>
  </dialog>
</template>

<style scoped>
.workspace-notifications {
  width: min(40rem, calc(100vw - 2rem));
  max-height: calc(100dvh - 2rem);
  overflow: auto;
}
header, li, .notification-actions { display: flex; align-items: center; gap: .6rem; }
header, li { justify-content: space-between; }
h2 { margin: 0; }
ul { display: grid; gap: .45rem; padding: 0; list-style: none; }
li { flex-wrap: wrap; }
.notification-pane { flex: 1 1 12rem; text-align: left; overflow-wrap: anywhere; }
</style>
