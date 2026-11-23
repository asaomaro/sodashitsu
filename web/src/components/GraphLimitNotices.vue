<script setup lang="ts">
import type { GraphLimitNoticeRow } from '../graph-limit-notice';

defineProps<{ rows: readonly GraphLimitNoticeRow[] }>();
</script>

<template>
  <div class="graph-limit-notices" data-graph-limit-notices :role="rows.length ? 'status' : undefined" aria-live="polite">
    <p v-for="row in rows" :key="row.id" :data-graph-limit-notice="row.link" :title="row.link">
      連携の線（{{ row.link.slice(0, 8) }}）が上限の {{ row.limit }} 回に達したので止めました。
    </p>
  </div>
</template>

<style scoped>
.graph-limit-notices {
  position: fixed;
  inset: calc(env(safe-area-inset-top, 0px) + .8rem) calc(env(safe-area-inset-right, 0px) + .8rem) auto auto;
  z-index: 12;
  width: min(24rem, calc(100% - 1.6rem));
  display: grid;
  gap: .5rem;
  pointer-events: none;
}
.graph-limit-notices p {
  margin: 0;
  padding: .65rem .8rem;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: #272936;
  color: inherit;
  box-shadow: 0 4px 15px #0006;
  overflow-wrap: anywhere;
}
</style>
