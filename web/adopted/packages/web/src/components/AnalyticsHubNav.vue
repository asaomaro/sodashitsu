<script setup lang="ts">
import { analyticsSelected } from "../dashboard/navigation.js";
import { useViewStore } from "../store/view.js";

const view = useViewStore();

function openOverview(): void {
  analyticsSelected.value = false;
  view.setScreen("dashboard");
}
function openAnalytics(): void {
  analyticsSelected.value = true;
  view.setScreen("dashboard");
}
function openResources(): void {
  view.setScreen("resources");
}
function openHistory(): void {
  view.setScreen("history");
}
</script>

<template>
  <header class="analytics-hub-bar" data-analytics-hub-bar>
    <h2 class="hub-title">分析・状況</h2>
    <nav class="analytics-hub-nav" data-analytics-hub-nav aria-label="分析・状況の切り替え">
      <button
        type="button"
        :aria-pressed="view.screen === 'dashboard' && !analyticsSelected"
        @click="openOverview"
      >
        状況一覧
      </button>
      <button
        type="button"
        data-dash-analysis
        :aria-pressed="view.screen === 'dashboard' && analyticsSelected"
        @click="openAnalytics"
      >
        利用分析
      </button>
      <button
        type="button"
        data-screen-id="resources"
        :aria-pressed="view.screen === 'resources'"
        @click="openResources"
      >
        リソースモニター
      </button>
      <button
        type="button"
        data-screen-id="history"
        :aria-pressed="view.screen === 'history'"
        @click="openHistory"
      >
        セッション履歴
      </button>
    </nav>
  </header>
</template>

<style scoped>
.analytics-hub-bar {
  display: flex;
  align-items: center;
  gap: 14px;
  flex-wrap: wrap;
  padding: 10px 20px;
  min-height: 48px;
  box-sizing: border-box;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 55%, var(--soda-bg, #1e1f29));
  color: var(--soda-fg, #f8f8f2);
  flex: none;
}
.hub-title {
  margin: 0;
  font-size: 15px;
  font-weight: 700;
  white-space: nowrap;
}
.analytics-hub-nav {
  display: inline-flex;
  flex-wrap: wrap;
  gap: 4px;
  padding: 3px;
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 9px;
}
.analytics-hub-nav button {
  font: inherit;
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 76%, transparent);
  background: transparent;
  border: 1px solid transparent;
  border-radius: 6px;
  padding: 4px 12px;
  cursor: pointer;
  white-space: nowrap;
}
.analytics-hub-nav button:hover {
  color: var(--soda-fg, #f8f8f2);
  background: var(--soda-menu-hover-bg, #343746);
}
.analytics-hub-nav button[aria-pressed="true"] {
  color: var(--soda-fg, #f8f8f2);
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 20%, var(--soda-menu-bg, #282a36));
  border-color: color-mix(in srgb, var(--soda-accent, #62d8bd) 50%, var(--soda-menu-border, #44475a));
  font-weight: 600;
}
</style>
