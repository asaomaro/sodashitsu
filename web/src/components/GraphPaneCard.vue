<script setup lang="ts">
import type { GraphPane } from '../agent-graph';

defineProps<{ pane: GraphPane; disabled?: boolean }>();
const names = { claude: 'Claude Code', codex: 'Codex', copilot: 'Copilot CLI' };
</script>

<template>
  <button type="button" class="graph-pane" :data-graph-pane="pane.pane_id" :disabled="disabled">
    <strong>{{ pane.label || pane.pane_id.slice(0, 8) }}</strong>
    <small v-if="pane.label">{{ pane.pane_id.slice(0, 8) }}</small>
    <span>{{ pane.kind === 'app' ? 'アプリ' : pane.run_id ? '稼働中' : '停止中' }}</span>
    <span v-if="pane.agent">{{ names[pane.agent] }}</span>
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
