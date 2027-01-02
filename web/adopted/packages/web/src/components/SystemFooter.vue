<script setup lang="ts">
import { computed, inject, onBeforeUnmount, ref, watch } from "vue";
import {
  systemFooterDisplaySegments,
  systemFooterPlaceholder,
  type SystemResources,
} from "@sodashitsu/protocol";
import { SystemResourcePoller } from "@sodashitsu/client-core";
import { ActionDispatcherKey, ConnectionKey } from "../injection.js";
import { useSettingsStore } from "../store/settings.js";
import { useViewStore } from "../store/view.js";
import { useMachinesStore } from "../store/machines.js";
import { useNormalSessionStore } from "../store/normalSession.js";
import { displayStateFor, useSeenStore } from "../store/seen.js";
import {
  openRightPanel,
  rightPanelTab,
  setPjViewMode,
  toggleRightPanel,
} from "../store/pjPanel.js";

const settings = useSettingsStore();
const view = useViewStore();
const machines = useMachinesStore();
const session = useNormalSessionStore();
const seen = useSeenStore();
const conn = inject(ConnectionKey);
const actions = inject(ActionDispatcherKey, undefined);

const data = ref<SystemResources>();
const failed = ref(false);
const hidden = ref(document.hidden);
const resourceSegmentsEnabled = computed(() => settings.systemFooterSettings.enabled);
const segments = computed(() =>
  resourceSegmentsEnabled.value
    ? systemFooterDisplaySegments(data.value, settings.systemFooterSettings)
    : [],
);

const machineLabel = computed(
  () => machines.sections.find((m) => m.id === machines.selectedId)?.label ?? "ローカル",
);
const currentWorkspace = computed(() =>
  view.workspaceId ? session.workspaces.get(view.workspaceId) : undefined,
);
const agentStats = computed(() => {
  let working = 0;
  let blocked = 0;
  let total = 0;
  for (const pane of session.panes.values()) {
    if (!pane.agent) continue;
    total++;
    const st = displayStateFor(pane.agent, seen.getSeenSeq(pane.agent.instanceId, pane.agent.serverSeenSeq));
    if (st === "working") working++;
    else if (st === "blocked") blocked++;
  }
  return { total, working, blocked };
});

function openConnections(): void {
  view.setScreen("connections");
}
function openCurrentGit(): void {
  if (!view.workspaceId) return;
  setPjViewMode("git");
  view.setScreen("base");
}
function openInboxStatus(): void {
  if (view.screen === "base" || view.screen === "graph") {
    openRightPanel("inbox");
  } else {
    view.setScreen("inbox");
  }
}
function openResources(): void {
  view.setScreen("resources");
}
function onToggleRightPanel(): void {
  if (view.screen !== "base" && view.screen !== "graph") {
    view.setScreen("base");
    if (!rightPanelTab.value) toggleRightPanel();
    return;
  }
  toggleRightPanel();
}
function openHelp(): void {
  actions?.run({ type: "help" });
}

const poller = new SystemResourcePoller(
  () => (conn ? conn.request("server.resources", {}) : Promise.reject(new Error("disconnected"))),
  (next, error) => {
    data.value = next;
    failed.value = error;
  },
);
const visibility = () => {
  hidden.value = document.hidden;
};
document.addEventListener("visibilitychange", visibility);
watch(
  () => [resourceSegmentsEnabled.value && view.connectionState === "open" && !hidden.value, machines.selectedId] as const,
  ([active], previous) => {
    if (previous && previous[1] !== machines.selectedId) poller.setActive(false);
    poller.setActive(active);
  },
  { immediate: true },
);
onBeforeUnmount(() => {
  poller.setActive(false);
  document.removeEventListener("visibilitychange", visibility);
});
</script>

<template>
  <footer
    class="system-footer"
    data-system-footer
    aria-label="ステータスバー"
  >
    <div class="sf-left">
      <button
        data-assistant-feature
        type="button"
        class="sf-btn sf-gear soda-button-plain"
        aria-label="フッターの設定"
        title="フッターの設定"
        @click="view.openDialogWithContext({ kind: 'systemFooterSettings' })"
      >
        ⋮
      </button>

      <button
        type="button"
        class="sf-btn sf-item"
        title="外部接続を管理"
        @click="openConnections"
      >
        <span class="sf-dot" :class="{ ok: view.connectionState === 'open' }" aria-hidden="true" />
        <span>{{ machineLabel }}</span>
      </button>

      <button
        v-if="currentWorkspace"
        type="button"
        class="sf-btn sf-item"
        :title="`${currentWorkspace.label} の Git を開く`"
        @click="openCurrentGit"
      >
        <span>{{ currentWorkspace.label }}</span>
        <span v-if="currentWorkspace.git?.branch" class="sf-branch">
          ({{ currentWorkspace.git.branch }})
        </span>
      </button>
    </div>

    <div class="sf-right">
      <button
        v-if="agentStats.total > 0"
        type="button"
        class="sf-btn sf-item"
        :class="{ 'sf-warn': agentStats.blocked > 0 }"
        title="稼働エージェント・要対応を確認"
        @click="openInboxStatus"
      >
        <span>AI {{ agentStats.total }}</span>
        <span v-if="agentStats.working > 0">· 稼働 {{ agentStats.working }}</span>
        <span v-if="agentStats.blocked > 0">· 要対応 {{ agentStats.blocked }}</span>
      </button>

      <button
        v-if="resourceSegmentsEnabled"
        type="button"
        class="sf-btn footer-content"
        title="リソースモニターを開く（WSLのCPU・メモリはLinux側、ホストCPU・メモリはWindows側）"
        @click="openResources"
      >
        <span v-for="segment in segments" :key="segment.field" :class="`color-${segment.color}`">{{
          segment.text
        }}</span>
        <span v-if="!segments.length && settings.systemFooterSettings.fields.length">{{
          systemFooterPlaceholder(data, failed)
        }}</span>
      </button>

      <button
        type="button"
        class="sf-btn sf-icon"
        :class="{ active: !!rightPanelTab && (view.screen === 'base' || view.screen === 'graph') }"
        data-footer-right-panel
        title="右サイドバー（船長・要対応・連絡板）を開閉"
        aria-label="右サイドバーを開閉"
        :aria-pressed="!!rightPanelTab && (view.screen === 'base' || view.screen === 'graph')"
        @click="onToggleRightPanel"
      >
        <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
          <rect x="1.5" y="2.5" width="13" height="11" rx="1.6" fill="none" stroke="currentColor" stroke-width="1.3" />
          <path d="M10.2 2.5v11" fill="none" stroke="currentColor" stroke-width="1.3" />
        </svg>
      </button>

      <button
        type="button"
        class="sf-btn sf-icon"
        title="キー割り当て一覧（Ctrl+B ?）"
        aria-label="キー割り当て一覧"
        @click="openHelp"
      >
        ?
      </button>
    </div>
  </footer>
</template>

<style scoped>
.system-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex: 0 0 auto;
  min-width: 0;
  height: 24px;
  box-sizing: border-box;
  padding: 0 6px 0 0;
  font: 11.5px/22px system-ui, sans-serif;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 78%, transparent);
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 75%, var(--soda-bg, #1e1f29));
  border-top: 1px solid var(--soda-menu-border, #44475a);
  overflow: hidden;
  white-space: nowrap;
  user-select: none;
}
.sf-left,
.sf-right {
  display: flex;
  align-items: center;
  gap: 2px;
  min-width: 0;
}
.sf-right {
  flex-shrink: 0;
}
.sf-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 22px;
  padding: 0 7px;
  border: 0;
  border-radius: 3px;
  background: transparent;
  color: inherit;
  font: inherit;
  cursor: pointer;
  white-space: nowrap;
}
.sf-btn:hover {
  background: color-mix(in srgb, var(--soda-fg, #f8f8f2) 8%, transparent);
  color: var(--soda-fg, #f8f8f2);
}
.sf-gear {
  width: 24px;
  padding: 0;
  justify-content: center;
}
.sf-icon {
  width: 24px;
  padding: 0;
  justify-content: center;
}
.sf-icon.active {
  color: var(--soda-accent, #62d8bd);
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 14%, transparent);
}
.sf-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: color-mix(in srgb, var(--soda-fg, #f8f8f2) 40%, transparent);
}
.sf-dot.ok {
  background: var(--soda-accent, #62d8bd);
}
.sf-branch {
  opacity: 0.75;
}
.sf-warn {
  color: var(--soda-warn-fg, #e3b85f);
  font-weight: 600;
}
.footer-content {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  padding: 0 8px;
  overflow: hidden;
}
.color-normal {
  color: var(--soda-fg);
}
.color-muted {
  color: var(--soda-fg);
  opacity: 0.65;
}
.color-accent {
  color: var(--soda-accent);
}
.color-warn {
  color: var(--soda-warn-fg, #f1fa8c);
}
</style>
