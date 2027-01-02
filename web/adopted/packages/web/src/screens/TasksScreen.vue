<script setup lang="ts">
import { computed, inject, onMounted, ref, watch } from "vue";
import { ConnectionKey } from "../injection.js";
import { useNormalSessionStore } from "../store/normalSession.js";
import { useViewStore } from "../store/view.js";
import { setPjViewMode } from "../store/pjPanel.js";
import ScheduleScreen from "./ScheduleScreen.vue";

interface WorkItem {
  id: string;
  title: string;
  description: string;
  status: "todo" | "in_progress" | "review" | "done";
  priority: "high" | "medium" | "low";
  workspaceId: string | null;
  workspaceLabel: string;
  assignee: string;
  paneId: string | null;
  channelId: string | null;
  source: string;
  sourceRef: string | null;
  createdAtMs: number;
  updatedAtMs: number;
}

const COLUMNS: { id: WorkItem["status"]; label: string }[] = [
  { id: "todo", label: "未着手" },
  { id: "in_progress", label: "進行中" },
  { id: "review", label: "レビュー待ち" },
  { id: "done", label: "完了" },
];

const session = useNormalSessionStore();
const view = useViewStore();
const conn = inject(ConnectionKey, null);

const activeTab = ref<"kanban" | "schedules">("kanban");
const items = ref<WorkItem[]>([]);
const loading = ref(false);
const error = ref("");
const filterPj = ref("");
const filterPriority = ref("");

const creating = ref(false);
const newTitle = ref("");
const newDesc = ref("");
const newPriority = ref<"high" | "medium" | "low">("medium");
const newWorkspaceId = ref("");
const newAssignee = ref("");

const workspaces = computed(() => [...session.workspaces.values()]);

const filteredItems = computed(() =>
  items.value.filter((it) => {
    if (filterPj.value && it.workspaceLabel !== filterPj.value) return false;
    if (filterPriority.value && it.priority !== filterPriority.value) return false;
    return true;
  }),
);

const pjFilterOptions = computed(() => {
  const set = new Set<string>();
  for (const w of workspaces.value) set.add(w.label);
  for (const it of items.value) if (it.workspaceLabel) set.add(it.workspaceLabel);
  return [...set];
});

function columnItems(status: WorkItem["status"]): WorkItem[] {
  return filteredItems.value.filter((it) => it.status === status);
}

async function loadItems(): Promise<void> {
  loading.value = true;
  error.value = "";
  try {
    const resp = await fetch("/api/v1/work-items", { credentials: "same-origin" });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const data = (await resp.json()) as { items: WorkItem[] };
    items.value = data.items ?? [];
  } catch (e) {
    error.value = e instanceof Error ? e.message : "タスク一覧を取得できませんでした";
  } finally {
    loading.value = false;
  }
}

async function createItem(): Promise<void> {
  const title = newTitle.value.trim();
  if (!title) return;
  const ws = workspaces.value.find((w) => w.id === newWorkspaceId.value);
  try {
    const resp = await fetch("/api/v1/work-items", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        title,
        description: newDesc.value.trim(),
        priority: newPriority.value,
        workspaceId: ws?.id ?? null,
        workspaceLabel: ws?.label ?? "",
        assignee: newAssignee.value.trim(),
        source: "manual",
      }),
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    newTitle.value = "";
    newDesc.value = "";
    newAssignee.value = "";
    creating.value = false;
    await loadItems();
  } catch (e) {
    error.value = e instanceof Error ? e.message : "タスクを作成できませんでした";
  }
}

async function moveItem(item: WorkItem, delta: -1 | 1): Promise<void> {
  const idx = COLUMNS.findIndex((c) => c.id === item.status);
  const next = COLUMNS[idx + delta];
  if (!next) return;
  try {
    const resp = await fetch(`/api/v1/work-items/${encodeURIComponent(item.id)}`, {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ status: next.id }),
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    await loadItems();
  } catch (e) {
    error.value = e instanceof Error ? e.message : "ステータスを更新できませんでした";
  }
}

async function removeItem(item: WorkItem): Promise<void> {
  try {
    const resp = await fetch(`/api/v1/work-items/${encodeURIComponent(item.id)}`, {
      method: "DELETE",
      credentials: "same-origin",
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    await loadItems();
  } catch (e) {
    error.value = e instanceof Error ? e.message : "タスクを削除できませんでした";
  }
}

function jumpToPane(paneId: string): void {
  const pane = session.panes.get(paneId);
  const tab = pane ? session.tabs.get(pane.tabId) : undefined;
  setPjViewMode("terminal");
  view.setScreen("base");
  if (tab) view.selectWorkspace(tab.workspaceId);
  if (pane) view.tabId = pane.tabId;
  view.focusPane(paneId);
  void conn?.request("pane.focus", { paneId }).catch(() => undefined);
}

function priorityLabel(p: string): string {
  return p === "high" ? "高" : p === "low" ? "低" : "中";
}

function sourceLabel(s: string): string {
  return (
    { captain: "船長", board: "連絡板", outlook: "Outlook", teams: "Teams", agent: "AI" }[s] ?? ""
  );
}

watch(
  () => view.screen,
  (s) => {
    if (s === "schedule" && activeTab.value === "kanban") void loadItems();
  },
);
onMounted(() => void loadItems());
</script>

<template>
  <section class="tasks-screen" data-tasks-screen aria-label="タスクと予約">
    <header class="tasks-head">
      <div class="head-left">
        <h2>タスク・予約</h2>
        <div class="mode-tabs" role="tablist">
          <button type="button" :aria-pressed="activeTab === 'kanban'" @click="activeTab = 'kanban'; loadItems()">
            タスクボード ({{ items.length }})
          </button>
          <button type="button" :aria-pressed="activeTab === 'schedules'" @click="activeTab = 'schedules'">
            処理の予約
          </button>
        </div>
      </div>

      <div v-if="activeTab === 'kanban'" class="head-controls">
        <select v-model="filterPj" aria-label="PJ で絞り込み">
          <option value="">すべての PJ</option>
          <option v-for="p in pjFilterOptions" :key="p" :value="p">{{ p }}</option>
        </select>
        <select v-model="filterPriority" aria-label="優先度で絞り込み">
          <option value="">すべての優先度</option>
          <option value="high">優先度: 高</option>
          <option value="medium">優先度: 中</option>
          <option value="low">優先度: 低</option>
        </select>
        <button type="button" class="t-btn" @click="loadItems">更新</button>
        <button type="button" class="t-btn primary" @click="creating = !creating">
          {{ creating ? "閉じる" : "+ タスク追加" }}
        </button>
      </div>
    </header>

    <template v-if="activeTab === 'kanban'">
      <form v-if="creating" class="create-form" @submit.prevent="createItem">
        <input v-model="newTitle" type="text" placeholder="タスク名（必須）" required />
        <select v-model="newPriority">
          <option value="high">優先度: 高</option>
          <option value="medium">優先度: 中</option>
          <option value="low">優先度: 低</option>
        </select>
        <select v-model="newWorkspaceId">
          <option value="">PJ 指定なし</option>
          <option v-for="w in workspaces" :key="w.id" :value="w.id">{{ w.label }}</option>
        </select>
        <input v-model="newAssignee" type="text" placeholder="担当（例: Codex / 船長）" />
        <input v-model="newDesc" class="desc-input" type="text" placeholder="詳細メモ（任意）" />
        <button type="submit" class="t-btn primary">作成</button>
      </form>

      <p v-if="error" class="err-msg" role="alert">{{ error }}</p>

      <div class="kanban-grid" data-kanban-board>
        <section v-for="(col, colIdx) in COLUMNS" :key="col.id" class="kanban-col" :data-col="col.id">
          <header class="col-head">
            <strong>{{ col.label }}</strong>
            <span class="col-cnt">{{ columnItems(col.id).length }}</span>
          </header>
          <div class="col-body">
            <article v-for="item in columnItems(col.id)" :key="item.id" class="task-card" :class="'prio-' + item.priority">
              <div class="card-top">
                <span class="prio-badge" :class="'p-' + item.priority">{{ priorityLabel(item.priority) }}</span>
                <span v-if="item.workspaceLabel" class="meta-pill">{{ item.workspaceLabel }}</span>
                <span v-if="sourceLabel(item.source)" class="meta-pill src">{{ sourceLabel(item.source) }}</span>
              </div>
              <strong class="card-title">{{ item.title }}</strong>
              <p v-if="item.description" class="card-desc">{{ item.description }}</p>
              <div class="card-foot">
                <small v-if="item.assignee">担当: {{ item.assignee }}</small>
                <div class="card-btns">
                  <button v-if="item.paneId && session.panes.has(item.paneId)" type="button" class="mini-btn" @click="jumpToPane(item.paneId)">ペイン</button>
                  <button v-if="colIdx > 0" type="button" class="mini-btn" title="前の列へ" @click="moveItem(item, -1)">◀</button>
                  <button v-if="colIdx < COLUMNS.length - 1" type="button" class="mini-btn" title="次の列へ" @click="moveItem(item, 1)">▶</button>
                  <button type="button" class="mini-btn del" title="削除" @click="removeItem(item)">×</button>
                </div>
              </div>
            </article>
            <p v-if="!loading && columnItems(col.id).length === 0" class="col-empty">項目なし</p>
          </div>
        </section>
      </div>
    </template>

    <div v-else class="schedules-wrap">
      <ScheduleScreen />
    </div>
  </section>
</template>

<style scoped>
.tasks-screen {
  height: 100%;
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
}
.tasks-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  padding: 12px 20px;
  border-bottom: 1px solid var(--soda-menu-border);
  flex: none;
}
.head-left {
  display: flex;
  align-items: center;
  gap: 14px;
  flex-wrap: wrap;
}
.head-left h2 {
  margin: 0;
  font-size: 16px;
}
.mode-tabs {
  display: inline-flex;
  gap: 3px;
  padding: 3px;
  border-radius: 9px;
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
}
.mode-tabs button {
  font: inherit;
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg) 76%, transparent);
  background: transparent;
  border: 0;
  border-radius: 6px;
  padding: 4px 11px;
  cursor: pointer;
}
.mode-tabs button[aria-pressed="true"] {
  background: color-mix(in srgb, var(--soda-accent) 24%, var(--soda-bg));
  color: var(--soda-fg);
  font-weight: 600;
}
.head-controls {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.head-controls select,
.create-form input,
.create-form select,
.t-btn {
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 7px;
  padding: 5px 10px;
}
.t-btn {
  cursor: pointer;
}
.t-btn.primary {
  border-color: var(--soda-accent);
  background: color-mix(in srgb, var(--soda-accent) 20%, var(--soda-menu-bg));
  font-weight: 600;
}
.create-form {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  padding: 12px 20px;
  border-bottom: 1px solid var(--soda-menu-border);
  background: color-mix(in srgb, var(--soda-menu-bg) 55%, var(--soda-bg));
}
.create-form input {
  min-width: 170px;
  flex: 1;
}
.create-form .desc-input {
  flex: 2;
}
.err-msg {
  margin: 8px 20px 0;
  font-size: 12px;
  color: var(--soda-warn-fg, #e3b85f);
}
.kanban-grid {
  flex: 1;
  display: grid;
  grid-template-columns: repeat(4, minmax(220px, 1fr));
  gap: 14px;
  padding: 16px 20px;
  overflow: auto;
  min-height: 0;
}
.kanban-col {
  display: flex;
  flex-direction: column;
  background: color-mix(in srgb, var(--soda-menu-bg) 52%, var(--soda-bg));
  border: 1px solid var(--soda-menu-border);
  border-radius: 12px;
  min-height: 0;
}
.col-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 10px 12px;
  border-bottom: 1px solid color-mix(in srgb, var(--soda-menu-border) 70%, transparent);
  font-size: 13px;
}
.col-cnt {
  font-size: 11px;
  padding: 1px 7px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--soda-fg) 12%, transparent);
}
.col-body {
  flex: 1;
  overflow-y: auto;
  padding: 10px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.task-card {
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 9px;
  padding: 10px 11px;
  display: grid;
  gap: 6px;
}
.prio-high {
  border-left: 3px solid #f2727d;
}
.prio-medium {
  border-left: 3px solid var(--soda-accent, #62d8bd);
}
.card-top {
  display: flex;
  align-items: center;
  gap: 5px;
  flex-wrap: wrap;
}
.prio-badge,
.meta-pill {
  font-size: 10px;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
}
.p-high {
  color: #f2727d;
  border-color: rgba(242, 114, 125, 0.45);
}
.p-medium {
  color: var(--soda-accent, #62d8bd);
}
.meta-pill.src {
  color: #b4afff;
}
.card-title {
  font-size: 13px;
  overflow-wrap: anywhere;
}
.card-desc {
  margin: 0;
  font-size: 11.5px;
  color: color-mix(in srgb, var(--soda-fg) 74%, transparent);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.card-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  margin-top: 2px;
}
.card-foot small {
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
}
.card-btns {
  display: flex;
  gap: 4px;
  margin-left: auto;
}
.mini-btn {
  font: inherit;
  font-size: 11px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 5px;
  padding: 2px 6px;
  cursor: pointer;
}
.mini-btn.del:hover {
  color: #f2727d;
}
.col-empty {
  text-align: center;
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg) 48%, transparent);
  margin: 14px 0;
}
.schedules-wrap {
  flex: 1;
  min-height: 0;
  overflow: auto;
}
@media (max-width: 960px) {
  .kanban-grid {
    grid-template-columns: repeat(2, minmax(220px, 1fr));
  }
}
</style>
