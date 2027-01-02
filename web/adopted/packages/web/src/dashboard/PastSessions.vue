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
const unsupported = computed(() => false);
let generation = 0;
const visible = () => view.screen === 'history' && pageVisible.value && machines.selectedId === LOCAL_MACHINE_ID && view.connectionState === 'open';
function load() {
  if (!history || !native || !visible()) return;
  const ownerGeneration = generation, connection = native.client.localManagementConnection();
  history.search({ query: query.value, limit: 100, ...(kind.value ? { kind: kind.value as never } : {}) },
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
  <section class="past-sessions" data-past-sessions>
    <div class="ps-head">
      <p class="ps-desc">
        ローカルに保存された Claude Code・Codex・Muse Code・Antigravity CLI・GitHub Copilot CLI の会話履歴です。
      </p>
      <form class="ps-form" @submit.prevent="load">
        <input
          v-model="query"
          class="ps-input"
          aria-label="過去セッションを検索"
          placeholder="メッセージ・フォルダ・IDで検索…"
        />
        <select v-model="kind" class="ps-select" aria-label="エージェント">
          <option value="">すべてのエージェント</option>
          <option value="claude">Claude Code</option>
          <option value="codex">Codex</option>
          <option value="muse">Muse Code</option>
          <option value="agy">Antigravity CLI</option>
          <option value="copilot">GitHub Copilot CLI</option>
        </select>
        <button data-assistant-action type="submit" class="ps-btn primary" :disabled="busy">
          {{ searching ? "検索中…" : busy ? "処理中…" : "検索・更新" }}
        </button>
      </form>
    </div>

    <p v-if="unsupported" class="ps-notice">この種類の過去セッションは対応していません。</p>
    <p v-if="error" class="ps-notice warn" role="alert">{{ error }}</p>
    <p v-if="partial" class="ps-notice">探索上限内のセッションを表示しています。</p>
    <p v-if="loaded && !rows.length" class="ps-empty">該当するセッション履歴はありません。</p>

    <ul v-if="rows.length" class="ps-list">
      <li v-for="row in rows" :key="row.kind + row.session_id" class="ps-card">
        <div class="ps-card-main">
          <div class="ps-card-top">
            <span class="ps-kind-pill">{{ row.kind }}</span>
            <strong class="ps-title">{{ row.title }}</strong>
          </div>
          <div class="ps-meta">
            <span class="ps-cwd">{{ row.cwd ?? "フォルダ不明" }}</span>
            <span class="ps-time">{{ new Date(row.updated_at).toLocaleString() }}</span>
          </div>
        </div>
        <button
          data-assistant-action
          type="button"
          class="ps-btn"
          :disabled="busy || !view.focusedPaneId"
          @click="resume(row)"
        >
          別ペインで再開
        </button>
      </li>
    </ul>
  </section>
</template>
<style scoped>
.past-sessions {
  max-width: 1080px;
  width: 100%;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.ps-head {
  background: var(--soda-menu-bg, #282a36);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 12px;
  padding: 14px 16px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.ps-desc {
  margin: 0;
  font-size: 12.5px;
  line-height: 1.55;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 72%, transparent);
}
.ps-form {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
  align-items: center;
}
.ps-input {
  flex: 1 1 240px;
  font: inherit;
  font-size: 13px;
  color: var(--soda-fg, #f8f8f2);
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 8px;
  padding: 7px 10px;
}
.ps-select {
  font: inherit;
  font-size: 12.5px;
  color: var(--soda-fg, #f8f8f2);
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 8px;
  padding: 7px 10px;
}
.ps-btn {
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 7px;
  padding: 6px 12px;
  cursor: pointer;
  white-space: nowrap;
  flex-shrink: 0;
}
.ps-btn:hover:not(:disabled) {
  background: var(--soda-menu-hover-bg, #343746);
}
.ps-btn.primary {
  border-color: var(--soda-accent, #62d8bd);
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 20%, var(--soda-bg, #1e1f29));
  font-weight: 600;
}
.ps-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.ps-notice {
  margin: 0;
  font-size: 12px;
  padding: 8px 12px;
  border-radius: 8px;
  background: var(--soda-menu-bg, #282a36);
  border: 1px solid var(--soda-menu-border, #44475a);
}
.ps-notice.warn {
  color: var(--soda-warn-fg, #e3b85f);
  border-color: color-mix(in srgb, var(--soda-warn-fg, #e3b85f) 55%, transparent);
}
.ps-empty {
  margin: 0;
  padding: 28px 16px;
  text-align: center;
  font-size: 13px;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 60%, transparent);
  background: var(--soda-menu-bg, #282a36);
  border: 1px dashed var(--soda-menu-border, #44475a);
  border-radius: 12px;
}
.ps-list {
  margin: 0;
  padding: 0;
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.ps-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  padding: 12px 15px;
  border-radius: 10px;
  background: var(--soda-menu-bg, #282a36);
  border: 1px solid var(--soda-menu-border, #44475a);
}
.ps-card-main {
  display: flex;
  flex-direction: column;
  gap: 5px;
  min-width: 0;
  flex: 1;
}
.ps-card-top {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.ps-kind-pill {
  font-size: 10.5px;
  font-weight: 600;
  text-transform: uppercase;
  padding: 2px 7px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 16%, var(--soda-bg));
  color: var(--soda-accent, #62d8bd);
  flex-shrink: 0;
}
.ps-title {
  font-size: 13.5px;
  overflow-wrap: anywhere;
}
.ps-meta {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
  font-size: 11.5px;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 64%, transparent);
}
.ps-cwd {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  overflow-wrap: anywhere;
}
.ps-time {
  white-space: nowrap;
}
</style>
