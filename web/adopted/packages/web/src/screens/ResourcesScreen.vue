<script setup lang="ts">
import ResourceMonitorView from "../resources/ResourceMonitorView.vue";
import { useViewStore } from "../store/view.js";
import { useMachinesStore } from "../store/machines.js";
const view = useViewStore(),
  machines = useMachinesStore();
</script>
<template>
  <section v-if="view.screen === 'resources'" class="resources-screen" aria-label="リソースモニター">
    <ResourceMonitorView :key="machines.selectedId" />
  </section>
</template>
<style scoped>
.resources-screen {
  height: 100%;
  min-width: 0;
  color: var(--soda-fg);
  background: var(--soda-bg);
}
</style>
