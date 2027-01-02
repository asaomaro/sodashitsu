<script setup lang="ts">
import PastSessions from "../dashboard/PastSessions.vue";
import { useMachinesStore } from "../store/machines.js";
const machines = useMachinesStore();
</script>
<template>
  <section class="history-screen" aria-label="セッション履歴">
    <PastSessions :key="machines.selectedId" />
  </section>
</template>
<style scoped>
.history-screen {
  height: 100%;
  overflow: auto;
  padding: 20px 24px 32px;
  box-sizing: border-box;
  min-width: 0;
  color: var(--soda-fg);
  background: var(--soda-bg);
}
</style>
