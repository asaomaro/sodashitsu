<script setup lang="ts">
import { computed, inject, onBeforeUnmount, ref, watch } from "vue";
import { LOCAL_MACHINE_ID } from "@sodashitsu/client-core";
import type { HistorySession } from "../../../../../src/agent-history";
import { NativeHistory, type HistoryOwner } from "../../../../../candidate/native-history";
import { NativeCompositionKey } from "../injection.js";
import { useSessionStore } from "../store/session.js";
import { useMachinesStore } from "../store/machines.js";
import { useViewStore } from "../store/view.js";

const native = inject(NativeCompositionKey, null), session = useSessionStore(), view = useViewStore(), machines = useMachinesStore();
const query = ref(""), kind = ref(""), revision = ref(0), pageVisible = ref(!document.hidden);
const history = native ? new NativeHistory(native.client, () => { revision.value++; }) : null;
const rows = computed(() => { revision.value; return history?.rows ?? []; });
const busy = computed(() => { revision.value; return history?.resuming ?? false; });
const searching = computed(() => { revision.value; return history?.searching ?? false; });
const partial = computed(() => { revision.value; return history?.partial ?? false; });
const error = computed(() => { revision.value; return history?.error ?? ""; });
const loaded = computed(() => { revision.value; return history?.loaded ?? false; });
const unsupported = computed(() => !!kind.value && kind.value !== 'claude' && kind.value !== 'codex' && kind.value !== 'copilot' && kind.value !== 'agy' && kind.value !== 'muse');
let generation = 0;
const visible = () => view.screen === 'history' && pageVisible.value && machines.selectedId === LOCAL_MACHINE_ID && view.connectionState === 'open';
function load() {
  if (!history || !native || !visible()) return;
  if (unsupported.value) { history.invalidate(); return; }
  const ownerGeneration = generation, connection = native.client.localManagementConnection();
  history.search({ query: query.value, limit: 100, ...(kind.value === 'claude' || kind.value === 'codex' || kind.value === 'copilot' || kind.value === 'agy' || kind.value === 'muse' ? { kind: kind.value } : {}) },
    () => generation === ownerGeneration && visible() && connection());
}
function owner(): HistoryOwner | null {
  if (!native || !visible()) return null;
  const pane = view.focusedPaneId, workspace = view.workspaceId, tab = view.tabId;
  if (!pane || !workspace || !tab || session.panes.get(pane)?.tabId !== tab || session.tabs.get(tab)?.workspaceId !== workspace) return null;
  const workspaceInfo = session.workspaces.get(workspace);
  if (!workspaceInfo) return null;
  const project = workspaceInfo.projectDir, cwd = workspaceInfo.cwd;
  const status = native.client.statuses.get(pane);
  if (status?.status !== 'running' || !status.run_id) return null;
  const source = { workspace_id: workspace, pane_id: pane, run_id: status.run_id };
  const ownerGeneration = generation, connection = native.client.localManagementConnection();
  const current = () => generation === ownerGeneration && visible() && connection() &&
    view.workspaceId === workspace && view.tabId === tab && view.focusedPaneId === pane &&
    session.panes.get(pane)?.tabId === tab && session.tabs.get(tab)?.workspaceId === workspace &&
    session.workspaces.get(workspace)?.projectDir === project && session.workspaces.get(workspace)?.cwd === cwd &&
    native.client.statuses.get(pane)?.status === 'running' && native.client.statuses.get(pane)?.run_id === source.run_id;
  return { source, tab, current, childPresent: child => child.workspace_id === workspace &&
    session.tabs.get(child.tab_id)?.workspaceId === workspace && session.panes.get(child.pane_id)?.tabId === child.tab_id };
}
async function resume(row: HistorySession) {
  const fixed = owner();
  if (!history || !fixed) return;
  const child = await history.resume(row, fixed);
  if (!child || !fixed.current() || !fixed.childPresent(child)) return;
  view.setView(child.workspace_id, child.tab_id);
  view.focusPane(child.pane_id);
  view.setScreen("base");
  view.closeDashboard();
}
watch([query, kind], () => { history?.invalidate(); }, { flush: 'sync' });
function visibilityChanged() { pageVisible.value = !document.hidden; }
document.addEventListener('visibilitychange', visibilityChanged);
watch([() => view.screen, () => view.connectionState, () => view.workspaceId, () => view.tabId,
  () => view.focusedPaneId, () => machines.selectedId, () => pageVisible.value,
  () => session.workspaces.get(view.workspaceId ?? '')?.projectDir,
  () => session.workspaces.get(view.workspaceId ?? '')?.cwd], () => {
  generation++;
  history?.invalidate();
  if (visible()) load();
}, { immediate: true, flush: 'sync' });
onBeforeUnmount(() => { generation++; history?.invalidate(); document.removeEventListener('visibilitychange', visibilityChanged); });
</script>
<template>
  <section class="past-sessions">
    <p>
      ローカルに保存されたClaude Code・Codex・Muse Code・Antigravity CLI・GitHub Copilot CLIの会話です。各CLIの再開一覧とは索引や絞り込みが異なる場合があります。
    </p>
    <form @submit.prevent="load">
      <input
        v-model="query"
        aria-label="過去セッションを検索"
        placeholder="メッセージ・フォルダ・IDで検索"
      /><select v-model="kind" aria-label="エージェント">
        <option value="">すべて</option>
        <option value="claude">Claude Code</option>
        <option value="codex">Codex</option><option value="muse">Muse Code</option><option value="agy">Antigravity CLI</option><option value="copilot">GitHub Copilot CLI</option></select
      ><button data-assistant-action :disabled="busy">{{ searching ? "検索中…" : busy ? "処理中…" : "検索・更新" }}</button>
    </form>
    <p v-if="unsupported">この種類の過去セッションは対応していません。</p>
    <p v-if="error" role="alert">{{ error }}</p>
    <p v-if="partial">探索上限内のセッションを表示しています。</p>
    <p v-if="loaded && !rows.length">セッションはありません。</p>
    <ul>
      <li v-for="row in rows" :key="row.kind + row.session_id">
        <strong>{{ row.title }}</strong
        ><span
          >{{ row.kind }} · {{ row.cwd ?? "フォルダ不明" }} ·
          {{ new Date(row.updated_at).toLocaleString() }}</span
        ><button data-assistant-action :disabled="busy || !view.focusedPaneId" @click="resume(row)">
          別ペインで再開
        </button>
      </li>
    </ul>
  </section>
</template>
<style scoped>
.past-sessions {
  margin-top: 20px;
  padding: 12px;
  border-top: 1px solid var(--soda-menu-border, #44475a);
}
form {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
}
input,
select,
button {
  background: var(--soda-input-bg, #343746);
  color: var(--soda-fg, #f8f8f2);
}
option {
  background: var(--soda-menu-bg, #282a36);
  color: var(--soda-fg, #f8f8f2);
}
ul {
  padding: 0;
  list-style: none;
  overflow: auto;
}
li {
  padding: 8px;
  display: grid;
  gap: 4px;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
}
li span {
  font-size: 0.85em;
  overflow-wrap: anywhere;
}
</style>
