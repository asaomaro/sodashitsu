<script setup lang="ts">
import { computed, inject, ref } from "vue";
import { ConnectionKey } from "../injection.js";
import { useNormalSessionStore } from "../store/normalSession.js";
import { useSeenStore, displayStateFor } from "../store/seen.js";
import { useViewStore } from "../store/view.js";
import { useChildConversationStore } from "../store/childConversation.js";
import { observedAgentModel, subagentModelLabel, subagentStateLabel } from "@sodashitsu/client-core";
import { setPjViewMode } from "../store/pjPanel.js";
import { kindLabel } from "../dashboard/dashboardModel.js";
import StateIcon from "../components/StateIcon.vue";

const session = useNormalSessionStore();
const seen = useSeenStore();
const view = useViewStore();
const childConversation = useChildConversationStore();
const conn = inject(ConnectionKey, null);

type StateFilter = "all" | "working" | "blocked" | "done";
const stateFilter = ref<StateFilter>("all");
const workspaceFilter = ref<string>("");

const allAgents = computed(() => {
  const rows = [];
  for (const pane of session.panes.values()) {
    if (!pane.agent) continue;
    const tab = session.tabs.get(pane.tabId);
    const ws = tab ? session.workspaces.get(tab.workspaceId) : undefined;
    const state = displayStateFor(pane.agent, seen.getSeenSeq(pane.agent.instanceId, pane.agent.serverSeenSeq)) ?? "unknown";
    const model = observedAgentModel(pane, undefined)?.text ?? "";
    rows.push({
      paneId: pane.id,
      tabId: pane.tabId,
      workspaceId: ws?.id ?? "",
      workspaceLabel: ws?.label ?? "PJ",
      agent: pane.agent,
      label: pane.agent.name || pane.agent.label || pane.title || pane.agent.kind,
      kind: pane.agent.kind,
      state,
      model,
      subagents: pane.agent.subagents?.items ?? [],
    });
  }
  const order: Record<string, number> = { blocked: 0, working: 1, done: 2, idle: 3, unknown: 4 };
  rows.sort((a, b) => (order[a.state] ?? 9) - (order[b.state] ?? 9) || a.workspaceLabel.localeCompare(b.workspaceLabel));
  return rows;
});

const workspaceOptions = computed(() => {
  const map = new Map<string, string>();
  for (const r of allAgents.value) {
    if (r.workspaceId) map.set(r.workspaceId, r.workspaceLabel);
  }
  return [...map.entries()].map(([id, label]) => ({ id, label }));
});

const counts = computed(() => {
  let working = 0, blocked = 0, done = 0;
  for (const r of allAgents.value) {
    if (r.state === "blocked") blocked++;
    else if (r.state === "working") working++;
    else if (r.state === "done") done++;
  }
  return { total: allAgents.value.length, working, blocked, done };
});

const filteredAgents = computed(() =>
  allAgents.value.filter((r) => {
    if (workspaceFilter.value && r.workspaceId !== workspaceFilter.value) return false;
    if (stateFilter.value !== "all" && r.state !== stateFilter.value) return false;
    return true;
  }),
);

function jumpToPane(workspaceId: string, tabId: string, paneId: string): void {
  setPjViewMode("terminal");
  view.setScreen("base");
  if (workspaceId) view.selectWorkspace(workspaceId);
  view.tabId = tabId;
  view.focusPane(paneId);
  void conn?.request("pane.focus", { paneId }).catch(() => undefined);
}
</script>

<template>
  <section class="agents-screen" data-agents-screen aria-label="稼働エージェント一覧">
    <header class="agents-head">
      <div>
        <h2>エージェント一覧</h2>
        <small>全 PJ 横断で稼働中のエージェント・サブエージェントを監視・操作</small>
      </div>
      <div class="agents-controls">
        <div class="state-tabs" role="group" aria-label="状態フィルタ">
          <button type="button" :aria-pressed="stateFilter === 'all'" @click="stateFilter = 'all'">すべて ({{ counts.total }})</button>
          <button type="button" :aria-pressed="stateFilter === 'working'" @click="stateFilter = 'working'">稼働中 ({{ counts.working }})</button>
          <button type="button" :aria-pressed="stateFilter === 'blocked'" @click="stateFilter = 'blocked'">承認・入力待 ({{ counts.blocked }})</button>
          <button type="button" :aria-pressed="stateFilter === 'done'" @click="stateFilter = 'done'">完了 ({{ counts.done }})</button>
        </div>
        <select v-model="workspaceFilter" class="pj-select" aria-label="PJ で絞り込み">
          <option value="">すべての PJ</option>
          <option v-for="ws in workspaceOptions" :key="ws.id" :value="ws.id">{{ ws.label }}</option>
        </select>
      </div>
    </header>

    <div class="agents-body">
      <div v-if="!filteredAgents.length" class="agents-empty">
        <p>{{ counts.total === 0 ? "現在、稼働中のエージェントはありません。" : "条件に一致するエージェントはありません。" }}</p>
      </div>

      <div v-else class="agents-grid">
        <article
          v-for="row in filteredAgents"
          :key="row.paneId"
          class="agent-card"
          :class="{ 'card-blocked': row.state === 'blocked', 'card-active': row.state === 'working' }"
        >
          <div class="card-top">
            <div class="card-title">
              <StateIcon :state="row.state" />
              <strong>{{ row.label }}</strong>
            </div>
            <span class="pj-pill">{{ row.workspaceLabel }}</span>
          </div>

          <div class="card-meta">
            <span class="kind-pill">{{ kindLabel(row.kind) }}</span>
            <span v-if="row.model" class="model-text">{{ row.model }}</span>
          </div>

          <div v-if="row.subagents.length" class="sub-list">
            <div class="sub-title">サブエージェント ({{ row.subagents.length }})</div>
            <button
              v-for="child in row.subagents.slice(0, 6)"
              :key="child.id"
              type="button"
              class="sub-item"
              :disabled="!child.canRequestTranscript"
              @click="child.canRequestTranscript && childConversation.open(row.paneId, child.id)"
            >
              <StateIcon variant="subagent" :state="child.state ?? 'unknown'" />
              <span class="sub-name">{{ child.description || child.type || child.id.slice(0, 8) }}</span>
              <small>{{ subagentModelLabel(child) || subagentStateLabel(child) }}</small>
            </button>
          </div>

          <div class="card-actions">
            <button
              type="button"
              class="act-btn primary"
              @click="jumpToPane(row.workspaceId, row.tabId, row.paneId)"
            >
              端末ペインへ移動
            </button>
          </div>
        </article>
      </div>
    </div>
  </section>
</template>

<style scoped>
.agents-screen {
  height: 100%;
  display: flex;
  flex-direction: column;
  min-width: 0;
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
}
.agents-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  flex-wrap: wrap;
  padding: 14px 20px;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
}
.agents-head h2 {
  margin: 0;
  font-size: 17px;
}
.agents-head small {
  font-size: 11.5px;
  color: color-mix(in srgb, var(--soda-fg) 70%, transparent);
}
.agents-controls {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}
.state-tabs {
  display: inline-flex;
  gap: 3px;
  padding: 3px;
  border-radius: 9px;
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
}
.state-tabs button {
  font: inherit;
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg) 78%, transparent);
  background: transparent;
  border: 0;
  border-radius: 6px;
  padding: 4px 10px;
  cursor: pointer;
}
.state-tabs button[aria-pressed="true"] {
  background: color-mix(in srgb, var(--soda-accent) 24%, var(--soda-bg));
  color: var(--soda-fg);
  font-weight: 600;
}
.pj-select {
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 8px;
  padding: 5px 10px;
}
.agents-body {
  flex: 1;
  overflow-y: auto;
  padding: 18px 20px;
}
.agents-empty {
  padding: 40px 20px;
  text-align: center;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
}
.agents-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
  gap: 14px;
}
.agent-card {
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 12px;
  padding: 14px 16px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.card-blocked {
  border-left: 3px solid var(--soda-warn-fg, #e3b85f);
}
.card-active {
  border-left: 3px solid var(--soda-accent, #62d8bd);
}
.card-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.card-title {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  font-size: 14px;
  min-width: 0;
}
.card-title strong {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.pj-pill,
.kind-pill {
  font-size: 11px;
  padding: 2px 8px;
  border-radius: 999px;
  border: 1px solid var(--soda-menu-border);
  background: var(--soda-bg);
}
.card-meta {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  font-size: 11.5px;
}
.model-text {
  color: color-mix(in srgb, var(--soda-fg) 72%, transparent);
}
.sub-list {
  display: grid;
  gap: 4px;
  padding-top: 8px;
  border-top: 1px solid color-mix(in srgb, var(--soda-menu-border) 60%, transparent);
}
.sub-title {
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
}
.sub-item {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  text-align: left;
  font: inherit;
  font-size: 11.5px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid color-mix(in srgb, var(--soda-menu-border) 70%, transparent);
  border-radius: 6px;
  padding: 4px 8px;
  cursor: pointer;
}
.sub-item:disabled {
  cursor: default;
  opacity: 0.8;
}
.sub-name {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.card-actions {
  margin-top: auto;
  display: flex;
  gap: 8px;
}
.act-btn {
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 7px;
  padding: 5px 11px;
  cursor: pointer;
}
.act-btn.primary {
  border-color: var(--soda-accent);
  background: color-mix(in srgb, var(--soda-accent) 18%, var(--soda-bg));
  font-weight: 600;
}
</style>
