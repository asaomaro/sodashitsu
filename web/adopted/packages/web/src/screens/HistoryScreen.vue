<script setup lang="ts">
import AnalyticsHubNav from "../components/AnalyticsHubNav.vue";
import PastSessions from "../dashboard/PastSessions.vue";
import { useMachinesStore } from "../store/machines.js";
const machines = useMachinesStore();
</script>
<template>
  <section class="history-screen" aria-label="セッション履歴">
    <header class="hub-screen-head">
      <h2>セッション履歴</h2>
      <AnalyticsHubNav />
    </header>
    <PastSessions :key="machines.selectedId" />
  </section>
</template>
<style scoped>
.history-screen {
  height: 100%;
  overflow: auto;
  padding: 12px 18px 18px;
  box-sizing: border-box;
  min-width: 0;
  color: var(--soda-fg);
  background: var(--soda-bg);
}
.hub-screen-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  margin-bottom: 14px;
  padding-bottom: 10px;
  border-bottom: 1px solid var(--soda-menu-border);
}
.hub-screen-head h2 {
  margin: 0;
  font-size: 16px;
}
</style>
