<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import type { GraphPane } from '../agent-graph';

const props = defineProps<{ pane: GraphPane; disabled?: boolean }>();
const now = ref(performance.now());
let timer: ReturnType<typeof setTimeout> | undefined;
watch(() => props.pane.named_agent, named => {
  if (timer !== undefined) clearTimeout(timer);
  now.value = performance.now();
  if (named && named.deadline > now.value) timer = setTimeout(() => { now.value = performance.now(); }, named.deadline - now.value + 1);
}, { immediate: true });
onBeforeUnmount(() => { if (timer !== undefined) clearTimeout(timer); });
const currentName = computed(() => props.pane.named_agent && now.value < props.pane.named_agent.deadline ? props.pane.named_agent : undefined);
const names = { claude: 'Claude Code', codex: 'Codex', copilot: 'Copilot CLI' };
</script>

<template>
  <button type="button" class="graph-pane" :data-graph-pane="pane.pane_id" :disabled="disabled">
    <strong>{{ pane.label || pane.pane_id.slice(0, 8) }}</strong>
    <small v-if="pane.label">{{ pane.pane_id.slice(0, 8) }}</small>
    <span>{{ pane.kind === 'app' ? 'アプリ' : pane.run_id ? '稼働中' : '停止中' }}</span>
    <span v-if="pane.agent">{{ names[pane.agent] }}</span>
    <span v-if="currentName">担当: {{ currentName.name }} ({{ currentName.kind }})</span>
    <span v-if="pane.subagents">サブエージェント {{ pane.subagents.count }} 件<span v-if="pane.subagents.count_incomplete">（一部）</span></span>
  </button>
</template>

<style scoped>
.graph-pane {
  display: flex;
  flex-direction: column;
  gap: .25rem;
  width: 100%;
  height: 100%;
  min-height: 2.5rem;
  overflow-wrap: anywhere;
  text-align: left;
}
</style>
