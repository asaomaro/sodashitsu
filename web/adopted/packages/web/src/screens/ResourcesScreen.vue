<script setup lang="ts">
import AnalyticsHubNav from "../components/AnalyticsHubNav.vue";
import ResourceMonitorView from "../resources/ResourceMonitorView.vue";
import { useViewStore } from "../store/view.js";
import { useMachinesStore } from "../store/machines.js";
const view = useViewStore(),
  machines = useMachinesStore();
</script>
<template>
  <section v-if="view.screen === 'resources'" class="resources-screen" aria-label="リソースモニター">
    <header class="hub-screen-head">
      <h2>リソースモニター</h2>
      <AnalyticsHubNav />
    </header>
    <div class="hub-screen-body">
      <ResourceMonitorView :key="machines.selectedId" />
    </div>
  </section>
</template>
<style scoped>
.resources-screen {
  height: 100%;
  display: flex;
  flex-direction: column;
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
  padding: 12px 18px;
  border-bottom: 1px solid var(--soda-menu-border);
}
.hub-screen-head h2 {
  margin: 0;
  font-size: 16px;
}
.hub-screen-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
}
</style>
