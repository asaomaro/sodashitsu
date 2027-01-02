<script setup lang="ts">
import { computed, inject, onBeforeUnmount, onMounted, ref } from "vue";
import { badgeText } from "@sodashitsu/client-core";
import { ActionDispatcherKey, LocalClientFactoryKey } from "../injection.js";
import { analyticsSelected } from "../dashboard/navigation.js";
import { useNotificationsStore } from "../store/notifications.js";
import { useNormalSessionStore } from "../store/normalSession.js";
import { useSeenStore, displayStateFor } from "../store/seen.js";
import { useViewStore } from "../store/view.js";
import {
  boardDrawerOpen,
  captainDrawerOpen,
  closeAllDrawers,
  inboxDrawerOpen,
  toggleBoardDrawer,
  toggleCaptainDrawer,
  toggleInboxDrawer,
} from "../store/pjPanel.js";
import ThemeModeToggle from "./ThemeModeToggle.vue";

const view = useViewStore();
const actions = inject(ActionDispatcherKey, null);
const notifications = useNotificationsStore();
const session = useNormalSessionStore();
const seen = useSeenStore();
const factory = inject(LocalClientFactoryKey, null);

const pendingPairings = ref(0);
const local = factory?.(() => void refreshPending());
let timer: ReturnType<typeof setInterval> | undefined;

async function refreshPending(): Promise<void> {
  try {
    if (local) {
      pendingPairings.value = (await local.request("machine.pairing_requests", {})).requests.length;
    }
  } catch {
    pendingPairings.value = 0;
  }
}

onMounted(() => {
  local?.start();
  timer = setInterval(() => void refreshPending(), 5000);
});
onBeforeUnmount(() => {
  local?.stop();
  if (timer) clearInterval(timer);
});

const blockedAgentCount = computed(() => {
  let n = 0;
  for (const pane of session.panes.values()) {
    if (pane.agent && displayStateFor(pane.agent, seen.getSeenSeq(pane.agent.instanceId, pane.agent.serverSeenSeq)) === "blocked") n++;
  }
  return n;
});

const activeAgentCount = computed(() => {
  let n = 0;
  for (const pane of session.panes.values()) {
    if (pane.agent) n++;
  }
  return n;
});
const agentBadge = computed(() => badgeText(activeAgentCount.value));

const inboxCount = computed(
  () => blockedAgentCount.value + pendingPairings.value + notifications.historyCount,
);
const inboxBadge = computed(() => badgeText(inboxCount.value));
const pairingBadge = computed(() => badgeText(pendingPairings.value));

const isAnalyticsHub = computed(
  () => view.screen === "dashboard" || view.screen === "resources" || view.screen === "history",
);

function onClickProjects(): void {
  if (view.screen === "base") {
    actions?.run({ type: "toggleSidebar" });
  } else {
    view.setScreen("base");
  }
}

function onClickCaptain(): void {
  if (view.screen === "base" || view.screen === "graph") {
    toggleCaptainDrawer();
  } else {
    closeAllDrawers();
    view.setScreen("captain");
  }
}

function onClickInbox(): void {
  if (view.screen === "base" || view.screen === "graph") {
    toggleInboxDrawer();
  } else {
    closeAllDrawers();
    view.setScreen("inbox");
  }
}

function onClickBoard(): void {
  if (view.screen === "base" || view.screen === "graph") {
    toggleBoardDrawer();
  } else {
    closeAllDrawers();
    view.setScreen("board");
  }
}

function openCompanionFull(id: "captain" | "inbox" | "board"): void {
  closeAllDrawers();
  view.setScreen(id);
}

function switchScreen(id: "agents" | "graph" | "schedule" | "dashboard" | "apps" | "connections"): void {
  closeAllDrawers();
  if (id === "graph") analyticsSelected.value = false;
  if (id === "dashboard") analyticsSelected.value = true;
  view.setScreen(id);
}

function openSettings(): void {
  view.openDialogWithContext({ kind: "settings" });
}
</script>

<template>
  <nav class="activity-rail" data-activity-rail aria-label="操舵室ナビゲーション">
    <div class="rail-group">
      <!-- 伴走・右サイドバー系（左クリック: 右パネル開閉 / 右クリック: 全画面で開く） -->
      <button
        data-assistant-feature
        type="button"
        class="rail-btn rail-btn-companion soda-button-plain"
        :class="{
          'rail-btn-active': view.screen === 'captain',
          'rail-btn-drawer-active': captainDrawerOpen && (view.screen === 'base' || view.screen === 'graph'),
        }"
        data-screen-id="captain"
        :aria-pressed="view.screen === 'captain' || captainDrawerOpen"
        title="船長（左クリック: 右パネル / 右クリック: 全画面）"
        aria-label="船長"
        @click="onClickCaptain"
        @contextmenu.prevent="openCompanionFull('captain')"
      >
        <svg viewBox="0 0 20 20" width="19" height="19" aria-hidden="true">
          <circle cx="10" cy="10" r="6.8" fill="none" stroke="currentColor" stroke-width="1.5" />
          <polygon points="10,5.2 11.9,10 10,14.8 8.1,10" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" />
        </svg>
        <span class="rail-label">船長</span>
      </button>

      <button
        data-assistant-feature
        type="button"
        class="rail-btn rail-btn-companion soda-button-plain"
        :class="{
          'rail-btn-active': view.screen === 'inbox',
          'rail-btn-drawer-active': inboxDrawerOpen && (view.screen === 'base' || view.screen === 'graph'),
        }"
        data-screen-id="inbox"
        data-notification-bell
        :aria-pressed="view.screen === 'inbox' || inboxDrawerOpen"
        :title="inboxCount > 0 ? `要対応インボックス（${inboxCount} 件・右クリックで全画面）` : '要対応インボックス（左クリック: 右パネル / 右クリック: 全画面）'"
        :aria-label="inboxCount > 0 ? `要対応インボックス（${inboxCount} 件）` : '要対応インボックス'"
        @click="onClickInbox"
        @contextmenu.prevent="openCompanionFull('inbox')"
      >
        <svg viewBox="0 0 20 20" width="19" height="19" aria-hidden="true">
          <path d="M10 2.5a4.5 4.5 0 0 0-4.5 4.5v2.4c0 .6-.2 1.2-.6 1.6l-1.3 1.5a.7.7 0 0 0 .5 1.1h11.8a.7.7 0 0 0 .5-1.1l-1.3-1.5c-.4-.4-.6-1-.6-1.6V7A4.5 4.5 0 0 0 10 2.5Z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" />
          <path d="M8 15.8a2 2 0 0 0 4 0" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
        </svg>
        <span class="rail-label">要対応</span>
        <span v-if="inboxBadge" class="rail-badge" :class="{ 'rail-badge-warn': blockedAgentCount > 0 || pendingPairings > 0 }" aria-hidden="true">{{ inboxBadge }}</span>
      </button>

      <button
        data-assistant-feature
        type="button"
        class="rail-btn rail-btn-companion soda-button-plain"
        :class="{
          'rail-btn-active': view.screen === 'board',
          'rail-btn-drawer-active': boardDrawerOpen && (view.screen === 'base' || view.screen === 'graph'),
        }"
        data-screen-id="board"
        :aria-pressed="view.screen === 'board' || boardDrawerOpen"
        title="連絡板（左クリック: 右パネル / 右クリック: 全画面）"
        aria-label="連絡板"
        @click="onClickBoard"
        @contextmenu.prevent="openCompanionFull('board')"
      >
        <svg viewBox="0 0 20 20" width="19" height="19" aria-hidden="true">
          <path d="M3.5 5.2A1.7 1.7 0 0 1 5.2 3.5h9.6a1.7 1.7 0 0 1 1.7 1.7v7.1a1.7 1.7 0 0 1-1.7 1.7H8.5l-3.4 2.6c-.4.3-.9 0-.9-.5V14h-.7a1.7 1.7 0 0 1-1.7-1.7V5.2Z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" />
          <path d="M6.8 7.5h6.4M6.8 10.3h4.2" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
        </svg>
        <span class="rail-label">連絡板</span>
      </button>

      <hr class="rail-divider" aria-hidden="true" />

      <!-- 中央メインステージ系 -->
      <button
        data-assistant-feature
        type="button"
        class="rail-btn soda-button-plain"
        :class="{ 'rail-btn-active': view.screen === 'base' }"
        data-screen-id="base"
        :aria-pressed="view.screen === 'base'"
        title="PJ・端末（再クリックでサイドバー開閉）"
        aria-label="PJ・端末"
        @click="onClickProjects"
      >
        <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true">
          <path d="M2.5 5.5A1.5 1.5 0 0 1 4 4h4l1.6 2H16a1.5 1.5 0 0 1 1.5 1.5v7A1.5 1.5 0 0 1 16 16H4a1.5 1.5 0 0 1-1.5-1.5v-9Z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" />
        </svg>
        <span class="rail-label">PJ</span>
      </button>

      <button
        data-assistant-feature
        type="button"
        class="rail-btn soda-button-plain"
        :class="{ 'rail-btn-active': view.screen === 'agents' }"
        data-screen-id="agents"
        :aria-pressed="view.screen === 'agents'"
        :title="activeAgentCount > 0 ? `エージェント一覧（${activeAgentCount} 件）` : 'エージェント一覧'"
        :aria-label="activeAgentCount > 0 ? `エージェント一覧（${activeAgentCount} 件）` : 'エージェント一覧'"
        @click="switchScreen('agents')"
      >
        <svg viewBox="0 0 20 20" width="19" height="19" aria-hidden="true">
          <rect x="4" y="6" width="12" height="9" rx="2.5" fill="none" stroke="currentColor" stroke-width="1.5" />
          <path d="M10 3v3M7.5 10.5h.01M12.5 10.5h.01M7.5 13h5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
        <span class="rail-label">AI</span>
        <span v-if="agentBadge" class="rail-badge" aria-hidden="true">{{ agentBadge }}</span>
      </button>

      <button
        data-assistant-feature
        type="button"
        class="rail-btn soda-button-plain"
        :class="{ 'rail-btn-active': view.screen === 'graph' }"
        data-screen-id="graph"
        :aria-pressed="view.screen === 'graph'"
        title="グラフ"
        aria-label="グラフ"
        @click="switchScreen('graph')"
      >
        <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true">
          <circle cx="5" cy="5.5" r="2.2" fill="none" stroke="currentColor" stroke-width="1.5" />
          <circle cx="15" cy="5.5" r="2.2" fill="none" stroke="currentColor" stroke-width="1.5" />
          <circle cx="10" cy="14.5" r="2.2" fill="none" stroke="currentColor" stroke-width="1.5" />
          <path d="M7 6.3 12.8 6.3M6.2 7.5 8.9 12.5M13.8 7.5 11.1 12.5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
        </svg>
        <span class="rail-label">グラフ</span>
      </button>

      <button
        data-assistant-feature
        type="button"
        class="rail-btn soda-button-plain"
        :class="{ 'rail-btn-active': view.screen === 'schedule' }"
        data-screen-id="schedule"
        :aria-pressed="view.screen === 'schedule'"
        title="タスクボード・処理の予約"
        aria-label="タスク"
        @click="switchScreen('schedule')"
      >
        <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true">
          <rect x="3" y="4" width="14" height="13" rx="2" fill="none" stroke="currentColor" stroke-width="1.5" />
          <path d="M6.5 2.5v3M13.5 2.5v3M3 8h14M7 11.5h2.5M7 14h5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
        </svg>
        <span class="rail-label">タスク</span>
      </button>

      <button
        data-assistant-feature
        type="button"
        class="rail-btn soda-button-plain"
        :class="{ 'rail-btn-active': isAnalyticsHub }"
        data-screen-id="dashboard"
        data-usage-analytics
        :aria-pressed="isAnalyticsHub"
        title="分析・状況（状況一覧 / 利用分析 / リソース / 履歴）"
        aria-label="分析・状況"
        @click="switchScreen('dashboard')"
      >
        <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true">
          <path d="M4 15.5V10M8.5 15.5V6.5M13 15.5V9M16.5 15.5V4.5" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
        </svg>
        <span class="rail-label">分析</span>
      </button>

      <button
        data-assistant-feature
        type="button"
        class="rail-btn soda-button-plain"
        :class="{ 'rail-btn-active': view.screen === 'apps' }"
        data-screen-id="apps"
        :aria-pressed="view.screen === 'apps'"
        title="独立アプリ（リモートデスクトップ・VS Code・Webプレビュー等）"
        aria-label="アプリ"
        @click="switchScreen('apps')"
      >
        <svg viewBox="0 0 20 20" width="19" height="19" aria-hidden="true">
          <rect x="3" y="3" width="5.8" height="5.8" rx="1.4" fill="none" stroke="currentColor" stroke-width="1.5" />
          <rect x="11.2" y="3" width="5.8" height="5.8" rx="1.4" fill="none" stroke="currentColor" stroke-width="1.5" />
          <rect x="3" y="11.2" width="5.8" height="5.8" rx="1.4" fill="none" stroke="currentColor" stroke-width="1.5" />
          <rect x="11.2" y="11.2" width="5.8" height="5.8" rx="1.4" fill="none" stroke="currentColor" stroke-width="1.5" />
        </svg>
        <span class="rail-label">アプリ</span>
      </button>

      <button
        data-assistant-feature
        type="button"
        class="rail-btn soda-button-plain"
        :class="{ 'rail-btn-active': view.screen === 'connections' }"
        data-screen-id="connections"
        :aria-pressed="view.screen === 'connections'"
        :title="pendingPairings ? `外部接続（承認待ち ${pendingPairings} 件）` : '外部接続'"
        :aria-label="pendingPairings ? `外部接続（承認待ち ${pendingPairings} 件）` : '外部接続'"
        @click="switchScreen('connections')"
      >
        <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true">
          <circle cx="10" cy="10" r="6.8" fill="none" stroke="currentColor" stroke-width="1.5" />
          <path d="M3.5 10h13M10 3.3c1.8 2 2.7 4.2 2.7 6.7S11.8 14.7 10 16.7c-1.8-2-2.7-4.2-2.7-6.7S8.2 5.3 10 3.3Z" fill="none" stroke="currentColor" stroke-width="1.3" />
        </svg>
        <span class="rail-label">接続</span>
        <span v-if="pairingBadge" class="rail-badge rail-badge-warn" aria-hidden="true">{{ pairingBadge }}</span>
      </button>
    </div>

    <div class="rail-group rail-bottom">
      <div class="rail-theme-wrap">
        <ThemeModeToggle variant="rail" />
      </div>

      <button
        data-assistant-feature
        type="button"
        class="rail-btn soda-button-plain"
        data-rail-settings
        title="設定"
        aria-label="設定"
        aria-haspopup="dialog"
        @click="openSettings"
      >
        <svg viewBox="0 0 24 24" width="19" height="19" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" />
          <circle cx="12" cy="12" r="3" />
        </svg>
        <span class="rail-label">設定</span>
      </button>
    </div>
  </nav>
</template>

<style scoped>
.activity-rail {
  width: 54px;
  flex: none;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  align-items: center;
  padding: 6px 0;
  background: color-mix(in srgb, var(--soda-bg, #1e1f29) 70%, var(--soda-menu-bg, #282a36));
  border-right: 1px solid var(--soda-menu-border, #44475a);
  user-select: none;
  z-index: 4;
}
.rail-group {
  display: flex;
  flex-direction: column;
  align-items: stretch;
  gap: 2px;
  width: 100%;
}
.rail-btn {
  position: relative;
  width: 100%;
  min-height: 44px;
  padding: 5px 2px;
  border-radius: 0;
  border: 0;
  background: transparent;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 54%, transparent);
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 3px;
  cursor: pointer;
  font: inherit;
  transition: color 0.12s ease, background 0.12s ease;
}
.rail-btn:hover {
  background: color-mix(in srgb, var(--soda-fg, #f8f8f2) 5%, transparent);
  color: var(--soda-fg, #f8f8f2);
}
.rail-btn:focus-visible {
  outline: 1.5px solid var(--soda-accent, #62d8bd);
  outline-offset: -2px;
}
.rail-btn-active {
  background: color-mix(in srgb, var(--soda-fg, #f8f8f2) 6%, transparent);
  color: var(--soda-fg, #f8f8f2);
}
.rail-btn-active::before {
  content: "";
  position: absolute;
  left: 0;
  top: 4px;
  bottom: 4px;
  width: 2px;
  background: var(--soda-accent, #62d8bd);
}
.rail-btn-drawer-active {
  background: color-mix(in srgb, #9b7dff 15%, transparent);
  color: #b89eff;
}
.rail-btn-drawer-active::after {
  content: "";
  position: absolute;
  right: 0;
  top: 4px;
  bottom: 4px;
  width: 2.5px;
  background: #9b7dff;
}
.rail-divider {
  width: 28px;
  height: 1px;
  margin: 5px auto;
  border: 0;
  background: var(--soda-menu-border, #44475a);
}
.rail-label {
  font-size: 9.5px;
  line-height: 1.1;
  letter-spacing: 0.01em;
}
.rail-badge {
  position: absolute;
  top: 3px;
  right: 5px;
  min-width: 15px;
  height: 15px;
  padding: 0 4px;
  border-radius: 999px;
  background: var(--soda-accent, #6070a1);
  color: var(--soda-accent-fg, #f8f8f2);
  font-size: 9.5px;
  font-weight: 700;
  display: grid;
  place-items: center;
  line-height: 1;
}
.rail-badge-warn {
  background: var(--soda-warn-fg, #e3b85f);
  color: #111;
}
.rail-theme-wrap {
  display: flex;
  justify-content: center;
  width: 100%;
}
</style>
