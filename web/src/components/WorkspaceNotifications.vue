<script setup lang="ts">
import { computed, nextTick, ref, useId, watch } from 'vue';
import type { HistoryRow } from '../notification-history';
import type { DesktopPermission, NotificationSettings } from '../notification-delivery';
import type { DecisionStatus, Notice, NotificationView } from '../notifications';

const props = defineProps<{
  open: boolean;
  view: NotificationView;
  history: readonly HistoryRow[];
  label: (notice: Notice) => string;
  headline: (notice: Notice) => string | undefined;
  settings: NotificationSettings;
  permission: DesktopPermission;
  permissionPending: boolean;
}>();
const emit = defineEmits<{
  close: [];
  openPane: [notice: Notice];
  decide: [notice: Notice, status: DecisionStatus];
  setting: [route: keyof NotificationSettings, enabled: boolean];
  requestPermission: [];
}>();
const dialog = ref<HTMLDialogElement>();
const title = useId();
const history = computed(() => props.history.filter(row => !props.view.deferred.some(item => item.notice_id === row.notice.notice_id)));
const waiting = computed(() => props.view.waiting.filter(row => !history.value.some(item => item.notice.notice_id === row.notice_id)));
function when(at: number) { return new Date(at).toLocaleString(); }
const permissionLabels: Record<DesktopPermission, string> = {
  default: 'ブラウザーで許可が必要です。',
  granted: 'ブラウザーで許可されています。',
  denied: 'ブラウザーで拒否されています。',
  unavailable: 'このブラウザーではOS通知を利用できません。',
};
function toggle(route: keyof NotificationSettings, event: Event): void {
  emit('setting', route, (event.target as HTMLInputElement).checked);
}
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
    <fieldset>
      <legend>通知設定</legend>
      <label><input type="checkbox" :checked="settings.toast" @change="toggle('toast', $event)"> 画面内通知</label>
      <label>
        <input type="checkbox" :checked="settings.desktop && permission === 'granted'"
          :disabled="permission !== 'granted' || permissionPending" @change="toggle('desktop', $event)">
        OS通知
      </label>
      <p role="status">{{ permissionLabels[permission] }}</p>
      <button v-if="permission === 'default'" type="button" class="quiet" :disabled="permissionPending"
        @click="emit('requestPermission')">OS通知を許可</button>
    </fieldset>
    <p v-if="view.phase === 'idle'" role="status">ワークスペースを選択してください。</p>
    <p v-else-if="view.phase === 'loading'" role="status">通知を読み込み中…</p>
    <p v-else-if="view.phase === 'disconnected'" role="status">接続が切れました。再接続してください。</p>
    <p v-else-if="view.phase === 'unavailable'" role="alert">通知を取得できませんでした。再接続してください。</p>
    <template v-else>
      <p v-if="view.feedback" role="alert">{{ feedback[view.feedback] }}</p>
      <p v-if="view.pending" role="status">判断を保存中…</p>
      <p v-if="waiting.length === 0 && view.deferred.length === 0 && history.length === 0" role="status">対応を待っている通知はありません。</p>
      <section v-if="waiting.length" aria-label="現在の通知">
        <h3>現在の通知</h3>
        <ul>
          <li v-for="row in waiting" :key="row.notice_id" :data-notice-id="row.notice_id">
            <button type="button" class="notification-pane quiet" @click="emit('openPane', row)">{{ label(row) }} <template v-if="headline(row)">· {{ headline(row) }} </template>· {{ row.kind === 'completed' ? '完了' : '入力待ち' }}</button>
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
            <button type="button" class="notification-pane quiet" @click="emit('openPane', row)">{{ label(row) }} <template v-if="headline(row)">· {{ headline(row) }} </template>· {{ row.kind === 'completed' ? '完了' : '入力待ち' }} · {{ row.occurred_at === undefined ? '発生時刻不明' : when(row.occurred_at) }}</button>
            <div class="notification-actions">
              <button type="button" :disabled="view.pending !== null" @click="emit('decide', row, 'resolved')">対応済み</button>
            </div>
          </li>
        </ul>
      </section>
    </template>
      <section v-if="history.length" aria-label="見送り履歴">
        <h3>見送り履歴</h3>
        <ul><li v-for="item in history" :key="item.notice.notice_id" :data-notice-id="item.notice.notice_id">
          <button type="button" class="notification-pane quiet" :disabled="view.phase !== 'ready'" @click="emit('openPane', item.notice)">
            {{ item.label }} <template v-if="headline(item.notice)">· {{ headline(item.notice) }} </template>· {{ item.notice.kind === 'completed' ? '完了' : '入力待ち' }} · {{ when(item.at) }}
          </button>
          <button type="button" :disabled="view.phase !== 'ready' || view.pending !== null" @click="emit('decide', item.notice, 'resolved')">対応済み</button>
        </li></ul>
      </section>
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
fieldset { margin: 1rem 0; border: 1px solid var(--border); border-radius: 8px; }
fieldset label { display: flex; align-items: center; gap: .35rem; margin: .35rem 0; }
fieldset input { display: inline; width: auto; margin: 0; }
fieldset p { margin: .4rem 0; }
ul { display: grid; gap: .45rem; padding: 0; list-style: none; }
li { flex-wrap: wrap; }
.notification-pane { flex: 1 1 12rem; text-align: left; overflow-wrap: anywhere; }
</style>
