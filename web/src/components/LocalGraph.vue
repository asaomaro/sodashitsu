<script setup lang="ts">
import { onMounted, ref } from 'vue';
import type { GraphLocation, GraphPane, GraphWorkspace } from '../agent-graph';

defineProps<{ workspaces: readonly GraphWorkspace[]; loading: boolean; checking: boolean; error: string }>();
const emit = defineEmits<{ refresh: []; close: []; select: [location: GraphLocation] }>();
const dialog = ref<HTMLDialogElement>(), refresh = ref<HTMLButtonElement>();
const names = { claude: 'Claude Code', codex: 'Codex', copilot: 'Copilot CLI' };

function caption(row: GraphPane): string {
  return row.label || row.pane_id.slice(0, 8);
}

function focusRefresh(): void {
  refresh.value?.focus();
}

defineExpose({ focusRefresh });
onMounted(() => {
  dialog.value?.showModal();
  focusRefresh();
});
</script>

<template>
  <dialog ref="dialog" class="local-graph" aria-labelledby="local-graph-title" @cancel.prevent="emit('close')">
    <header class="graph-heading">
      <h2 id="local-graph-title">連携グラフ</h2>
      <div>
        <button ref="refresh" type="button" @click="emit('refresh')">更新</button>
        <button type="button" class="quiet" @click="emit('close')">閉じる</button>
      </div>
    </header>
    <p v-if="error" role="alert">{{ error }}</p>
    <p v-if="loading || checking" role="status">{{ checking ? '移動先を確認中' : '読み込み中' }}</p>
    <p v-else-if="!error && !workspaces.length" role="status">ペインがありません。</p>

    <section v-for="workspace in workspaces" :key="workspace.workspace_id" class="graph-workspace">
      <h3>{{ workspace.label || workspace.workspace_id.slice(0, 8) }}</h3>
      <section v-for="tab in workspace.tabs" :key="tab.tab_id" class="graph-tab">
        <h4>{{ tab.label || tab.tab_id.slice(0, 8) }}</h4>
        <ul class="graph-panes">
          <li v-for="row in tab.panes" :key="row.pane_id">
            <button type="button" class="graph-pane" :data-graph-pane="row.pane_id" :disabled="loading || checking"
              @click="emit('select', { workspace_id: workspace.workspace_id, tab_id: tab.tab_id, pane_id: row.pane_id })">
              <strong>{{ caption(row) }}</strong>
              <small v-if="row.label">{{ row.pane_id.slice(0, 8) }}</small>
              <span>{{ row.kind === 'app' ? 'アプリ' : row.run_id ? '稼働中' : '停止中' }}</span>
              <span v-if="row.agent">{{ names[row.agent] }}</span>
              <span v-if="row.subagents">サブエージェント {{ row.subagents.count }} 件<span v-if="row.subagents.count_incomplete">（一部）</span></span>
            </button>
          </li>
        </ul>
      </section>
    </section>
  </dialog>
</template>

<style scoped>
.local-graph {
  width: min(54rem, calc(100vw - 2rem));
  max-height: min(80vh, 48rem);
  overflow: auto;
}
.graph-heading, .graph-heading div { display: flex; gap: .5rem; align-items: center; }
.graph-heading { justify-content: space-between; flex-wrap: wrap; }
.graph-workspace { padding: .75rem; border: 1px solid currentColor; border-radius: .5rem; }
.graph-workspace + .graph-workspace { margin-top: .75rem; }
.graph-workspace h3, .graph-tab h4 { margin: 0 0 .5rem; overflow-wrap: anywhere; }
.graph-tab + .graph-tab { margin-top: 1rem; }
.graph-panes {
  display: grid;
  gap: .5rem;
  grid-template-columns: repeat(auto-fit, minmax(min(11rem, 100%), 1fr));
  list-style: none;
  margin: 0;
  padding: 0;
}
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
