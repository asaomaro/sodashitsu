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
</template>

<style scoped>
.analytics-hub-nav {
  display: inline-flex;
  flex-wrap: wrap;
  gap: 4px;
  padding: 4px;
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 80%, transparent);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 10px;
}
.analytics-hub-nav button {
  font: inherit;
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 78%, transparent);
  background: transparent;
  border: 1px solid transparent;
  border-radius: 7px;
  padding: 5px 11px;
  cursor: pointer;
}
.analytics-hub-nav button:hover {
  color: var(--soda-fg, #f8f8f2);
  background: var(--soda-menu-hover-bg, #343746);
}
.analytics-hub-nav button[aria-pressed="true"] {
  color: var(--soda-fg, #f8f8f2);
  background: color-mix(in srgb, var(--soda-accent, #6070a1) 22%, var(--soda-menu-bg, #282a36));
  border-color: color-mix(in srgb, var(--soda-accent, #6070a1) 50%, var(--soda-menu-border, #44475a));
  font-weight: 600;
}
</style>
