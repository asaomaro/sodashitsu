<script setup lang="ts">
import type { Notice } from '../notifications';

defineProps<{ rows: readonly Notice[]; label: (notice: Notice) => string; headline: (notice: Notice) => string | undefined; blocked: boolean }>();
const emit = defineEmits<{ openPane: [notice: Notice]; close: [notice: Notice] }>();
</script>

<template>
  <ul v-if="rows.length" class="notification-toasts" aria-label="新しい通知">
    <li v-for="row in rows" :key="row.notice_id" :data-notification-toast="row.notice_id" :data-pane-id="row.pane_id">
      <p role="status"><strong>{{ row.kind === 'completed' ? 'ペインの作業が完了しました' : 'ペインで入力を待っています' }}</strong><br>{{ label(row) }}<template v-if="headline(row)"><br>{{ headline(row) }}</template></p>
      <div>
        <button type="button" :disabled="blocked" @click="emit('openPane', row)">ペインを開く</button>
        <button type="button" class="quiet" @click="emit('close', row)">閉じる</button>
      </div>
    </li>
  </ul>
</template>

<style scoped>
.notification-toasts {
  position: absolute;
  inset: .8rem .8rem auto auto;
  z-index: 10;
  display: grid;
  gap: .5rem;
  width: min(24rem, calc(100% - 1.6rem));
  max-height: calc(100% - 1.6rem);
  margin: 0;
  padding: .25rem;
  overflow-y: auto;
  list-style: none;
  pointer-events: none;
}
.notification-toasts li {
  padding: .75rem;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: #272936;
  box-shadow: 0 4px 15px #0006;
  pointer-events: auto;
}
.notification-toasts p { margin: 0 0 .5rem; overflow-wrap: anywhere; }
.notification-toasts li > div { display: flex; gap: .5rem; flex-wrap: wrap; }
.notification-toasts button { padding: .35rem .55rem; }
</style>
