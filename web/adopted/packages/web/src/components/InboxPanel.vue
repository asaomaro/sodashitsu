<script setup lang="ts">
import { computed, inject, onBeforeUnmount, onMounted, ref } from "vue";
import { ConnectionKey, LocalClientFactoryKey } from "../injection.js";
import { useNormalSessionStore } from "../store/normalSession.js";
import { useSeenStore, displayStateFor } from "../store/seen.js";
import { useNotificationsStore } from "../store/notifications.js";
import { useViewStore } from "../store/view.js";
import { closeInboxDrawer, openRightPanel, setPjViewMode } from "../store/pjPanel.js";
import StateIcon from "./StateIcon.vue";

const props = withDefaults(defineProps<{ drawer?: boolean }>(), { drawer: false });

const session = useNormalSessionStore();
const seen = useSeenStore();
const notifications = useNotificationsStore();
const view = useViewStore();
const conn = inject(ConnectionKey, null);
const factory = inject(LocalClientFactoryKey, null);

type FilterKind = "all" | "blocked" | "done" | "history" | "pairing";
const filter = ref<FilterKind>("all");

interface PairingItem {
  id: string;
  label: string;
}
const pairings = ref<PairingItem[]>([]);
const local = factory?.(() => void loadPairings());
let timer: ReturnType<typeof setInterval> | undefined;

async function loadPairings(): Promise<void> {
  try {
    if (!local) return;
    const res = await local.request("machine.pairing_requests", {});
    pairings.value = (res.requests ?? []).map((r: { id?: string; machine_name?: string; label?: string }, i: number) => ({
      id: r.id ?? String(i),
      label: r.machine_name ?? r.label ?? "外部PCからの接続申請",
    }));
  } catch {
    pairings.value = [];
  }
}

onMounted(() => {
  local?.start();
  void loadPairings();
  timer = setInterval(() => void loadPairings(), 5000);
});
onBeforeUnmount(() => {
  local?.stop();
  if (timer) clearInterval(timer);
});

const paneItems = computed(() => {
  const blocked: { paneId: string; wsName: string; label: string; kind: "blocked" | "done" }[] = [];
  const done: { paneId: string; wsName: string; label: string; kind: "blocked" | "done" }[] = [];
  for (const pane of session.panes.values()) {
    if (!pane.agent) continue;
    const st = displayStateFor(pane.agent, seen.getSeenSeq(pane.agent.instanceId, pane.agent.serverSeenSeq));
    const tab = session.tabs.get(pane.tabId);
    const ws = tab ? session.workspaces.get(tab.workspaceId) : undefined;
    const wsName = ws?.label ?? "PJ";
    const label = pane.agent.label || pane.title || pane.agent.kind;
    if (st === "blocked") blocked.push({ paneId: pane.id, wsName, label, kind: "blocked" });
    else if (st === "done") done.push({ paneId: pane.id, wsName, label, kind: "done" });
  }
  return { blocked, done };
});

const historyItems = computed(() => [...notifications.history].reverse());

const totalCount = computed(
  () => paneItems.value.blocked.length + paneItems.value.done.length + pairings.value.length + historyItems.value.length,
);

function jumpToPane(paneId: string): void {
  const pane = session.panes.get(paneId);
  const tab = pane ? session.tabs.get(pane.tabId) : undefined;
  setPjViewMode("terminal");
  view.setScreen("base");
  if (tab) view.selectWorkspace(tab.workspaceId);
  if (pane) view.tabId = pane.tabId;
  view.focusPane(paneId);
  void conn?.request("pane.focus", { paneId }).catch(() => undefined);
  if (props.drawer) closeInboxDrawer();
}

function openConnections(): void {
  view.setScreen("connections");
  if (props.drawer) closeInboxDrawer();
}

function expandToFull(): void {
  closeInboxDrawer();
  view.setScreen("inbox");
}

function dismissHistory(key: string): void {
  notifications.removeHistory(key);
}

function returnToRightPanel(): void {
  openRightPanel("inbox");
  view.setScreen("base");
}

function clearAllHistory(): void {
  notifications.clearHistory();
}
</script>

<template>
  <section class="inbox-panel" :class="{ 'inbox-drawer-mode': drawer }" data-inbox-panel aria-label="要対応インボックス">
    <header v-if="!drawer" class="inbox-head">
      <div>
        <h2>要対応インボックス</h2>
        <small>承認待ち・完了確認・接続申請・通知履歴を一元表示</small>
      </div>
      <div class="inbox-head-actions">
        <button type="button" class="inbox-btn" data-return-right-panel title="端末画面へ戻り右サイドバーに表示" @click="returnToRightPanel">右パネルに戻す</button>
      </div>
    </header>

    <div class="inbox-filters" role="group" aria-label="種別フィルタ">
      <button type="button" :aria-pressed="filter === 'all'" @click="filter = 'all'">すべて ({{ totalCount }})</button>
      <button type="button" :aria-pressed="filter === 'blocked'" @click="filter = 'blocked'">承認・入力待 ({{ paneItems.blocked.length }})</button>
      <button type="button" :aria-pressed="filter === 'done'" @click="filter = 'done'">完了 ({{ paneItems.done.length }})</button>
      <button type="button" :aria-pressed="filter === 'pairing'" @click="filter = 'pairing'">接続 ({{ pairings.length }})</button>
      <button type="button" :aria-pressed="filter === 'history'" @click="filter = 'history'">履歴 ({{ historyItems.length }})</button>
    </div>

    <div class="inbox-body">
      <p v-if="totalCount === 0" class="inbox-empty">現在、対応が必要な項目はありません。</p>

      <template v-if="(filter === 'all' || filter === 'blocked') && paneItems.blocked.length">
        <h3 class="inbox-section-title">承認・入力待ち</h3>
        <article v-for="item in paneItems.blocked" :key="'b:' + item.paneId" class="inbox-card inbox-card-warn">
          <div class="inbox-card-top">
            <span class="inbox-card-label"><StateIcon state="blocked" /> {{ item.label }}</span>
            <span class="inbox-pill inbox-pill-warn">{{ item.wsName }}</span>
          </div>
          <p class="inbox-card-desc">エージェントが入力または承認を待っています。</p>
          <div class="inbox-card-actions">
            <button type="button" class="inbox-btn inbox-btn-primary" @click="jumpToPane(item.paneId)">ペインへ移動</button>
          </div>
        </article>
      </template>

      <template v-if="(filter === 'all' || filter === 'pairing') && pairings.length">
        <h3 class="inbox-section-title">外部接続の承認待ち</h3>
        <article v-for="p in pairings" :key="'p:' + p.id" class="inbox-card inbox-card-warn">
          <div class="inbox-card-top">
            <span class="inbox-card-label">{{ p.label }}</span>
            <span class="inbox-pill inbox-pill-warn">外部接続</span>
          </div>
          <div class="inbox-card-actions">
            <button type="button" class="inbox-btn inbox-btn-primary" @click="openConnections">接続画面で確認</button>
          </div>
        </article>
      </template>

      <template v-if="(filter === 'all' || filter === 'done') && paneItems.done.length">
        <h3 class="inbox-section-title">完了・未確認</h3>
        <article v-for="item in paneItems.done" :key="'d:' + item.paneId" class="inbox-card inbox-card-ok">
          <div class="inbox-card-top">
            <span class="inbox-card-label"><StateIcon state="done" /> {{ item.label }}</span>
            <span class="inbox-pill">{{ item.wsName }}</span>
          </div>
          <div class="inbox-card-actions">
            <button type="button" class="inbox-btn" @click="jumpToPane(item.paneId)">結果を確認</button>
          </div>
        </article>
      </template>

      <template v-if="(filter === 'all' || filter === 'history') && historyItems.length">
        <div class="inbox-section-head">
          <h3 class="inbox-section-title">通知履歴</h3>
          <button type="button" class="inbox-link" @click="clearAllHistory">すべて消去</button>
        </div>
        <article v-for="entry in historyItems" :key="entry.key" class="inbox-card">
          <div class="inbox-card-top">
            <span class="inbox-card-label">{{ entry.label }}</span>
            <small class="inbox-time">{{ new Date(entry.at).toLocaleTimeString() }}</small>
          </div>
          <div class="inbox-card-actions">
            <button type="button" class="inbox-btn" @click="jumpToPane(entry.paneId)">ペインを開く</button>
            <button type="button" class="inbox-btn" @click="dismissHistory(entry.key)">消去</button>
          </div>
        </article>
      </template>
    </div>
  </section>
</template>

<style scoped>
.inbox-panel {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-width: 0;
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
}
.inbox-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 14px 18px;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
}
.inbox-head h2 {
  margin: 0;
  font-size: 16px;
}
.inbox-head small {
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 70%, transparent);
}
.inbox-head-actions {
  display: flex;
  gap: 6px;
}
.inbox-filters {
  display: flex;
  gap: 6px;
  flex-wrap: wrap;
  padding: 10px 18px;
  border-bottom: 1px solid color-mix(in srgb, var(--soda-menu-border) 65%, transparent);
}
.inbox-filters button {
  font: inherit;
  font-size: 11.5px;
  color: inherit;
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 999px;
  padding: 4px 10px;
  cursor: pointer;
}
.inbox-filters button[aria-pressed="true"] {
  border-color: var(--soda-accent);
  background: color-mix(in srgb, var(--soda-accent) 20%, var(--soda-menu-bg));
  font-weight: 600;
}
.inbox-body {
  flex: 1;
  overflow-y: auto;
  padding: 14px 18px;
  display: flex;
  flex-direction: column;
  gap: 10px;
  max-width: 880px;
  width: 100%;
  box-sizing: border-box;
}
.inbox-drawer-mode .inbox-body {
  max-width: none;
  padding: 12px 14px;
}
.inbox-section-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.inbox-section-title {
  margin: 8px 0 2px;
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg) 72%, transparent);
}
.inbox-card {
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 10px;
  padding: 11px 13px;
  display: grid;
  gap: 6px;
}
.inbox-card-warn {
  border-left: 3px solid var(--soda-warn-fg, #e3b85f);
}
.inbox-card-ok {
  border-left: 3px solid var(--soda-accent, #62d8bd);
}
.inbox-card-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.inbox-card-label {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-weight: 600;
  font-size: 13px;
  overflow-wrap: anywhere;
}
.inbox-card-desc {
  margin: 0;
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg) 76%, transparent);
}
.inbox-card-actions {
  display: flex;
  gap: 6px;
  flex-wrap: wrap;
}
.inbox-pill {
  font-size: 10.5px;
  padding: 2px 7px;
  border-radius: 999px;
  border: 1px solid var(--soda-menu-border);
  background: var(--soda-bg);
}
.inbox-pill-warn {
  color: var(--soda-warn-fg, #e3b85f);
  border-color: color-mix(in srgb, var(--soda-warn-fg, #e3b85f) 45%, transparent);
}
.inbox-btn {
  font: inherit;
  font-size: 11.5px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 7px;
  padding: 4px 10px;
  cursor: pointer;
}
.inbox-btn-primary {
  border-color: var(--soda-accent);
  background: color-mix(in srgb, var(--soda-accent) 18%, var(--soda-bg));
  font-weight: 600;
}
.inbox-link {
  font: inherit;
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 72%, transparent);
  background: transparent;
  border: 0;
  cursor: pointer;
}
.inbox-time,
.inbox-empty {
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg) 70%, transparent);
}
</style>
