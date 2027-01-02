<script setup lang="ts">
import { computed, inject, onBeforeUnmount, ref } from "vue";
import type { Tab } from "@sodashitsu/protocol";
import PaneFrame from "./PaneFrame.vue";
import PaneLayout from "./PaneLayout.vue";
import PluginView from "./PluginView.vue";
import TerminalPane from "./TerminalPane.vue";
import NativeTabView from "./NativeTabView.vue";
import { useSessionStore } from "../store/session.js";
import { NativeCompositionKey } from "../injection.js";
import { notificationZoomFor } from "../../../../../candidate/native-notification-open";
import {
  appFocusedWorkerId,
  appLayoutMode,
  appSplitRatio,
  setAppSplitRatio,
} from "../store/pjPanel.js";

const props = defineProps<{ tab: Tab; paneFrames?: boolean; followResize?: boolean; active?: boolean }>();
const native = inject(NativeCompositionKey, null);
const session = useSessionStore();
const stageEl = ref<HTMLElement | null>(null);
const dragging = ref(false);

const zoom = computed(() =>
  notificationZoomFor(props.tab, native?.notificationZoom.value ?? null, native?.client.connectionId ?? null),
);
const isNativeApp = computed(() => !!props.tab.nativeApp && !!props.tab.displayPaneId);
const showSplit = computed(() => isNativeApp.value && appLayoutMode.value === "split");
const appOnly = computed(() => isNativeApp.value && appLayoutMode.value === "app");
const showAppLayer = computed(
  () => props.active !== false && isNativeApp.value && (appLayoutMode.value === "app" || appLayoutMode.value === "split"),
);

const externalSplitPane = computed(() => {
  if (!isNativeApp.value || appLayoutMode.value === "app" || !appFocusedWorkerId.value) return null;
  const p = session.panes.get(appFocusedWorkerId.value);
  if (
    p &&
    !p.virtual &&
    session.tabs.get(p.tabId)?.workspaceId === props.tab.workspaceId &&
    p.tabId !== props.tab.id
  ) {
    return p;
  }
  return null;
});

const effectiveZoom = computed(() => {
  if (isNativeApp.value && appFocusedWorkerId.value) {
    const p = session.panes.get(appFocusedWorkerId.value);
    if (p && p.tabId === props.tab.id && !p.virtual) return p.id;
  }
  return zoom.value;
});

function onSplitPointerDown(ev: PointerEvent): void {
  dragging.value = true;
  (ev.currentTarget as HTMLElement).setPointerCapture(ev.pointerId);
}
function onSplitPointerMove(ev: PointerEvent): void {
  if (!dragging.value || !stageEl.value) return;
  const rect = stageEl.value.getBoundingClientRect();
  if (rect.width <= 0) return;
  const pct = ((ev.clientX - rect.left) / rect.width) * 100;
  setAppSplitRatio(pct);
}
function onSplitPointerUp(ev: PointerEvent): void {
  if (!dragging.value) return;
  dragging.value = false;
  try {
    (ev.currentTarget as HTMLElement).releasePointerCapture(ev.pointerId);
  } catch {
    // ignore
  }
}
onBeforeUnmount(() => {
  dragging.value = false;
});
</script>

<template>
  <PaneFrame :pane-id="tab.displayPaneId ?? ''" enabled presentation-only>
    <div ref="stageEl" class="tab-workspace" :class="{ 'tab-workspace-split': showSplit }">
      <NativeTabView
        v-if="active !== false && tab.nativeView && tab.nativeView !== 'web-preview'"
        :key="tab.id"
        class="tab-workspace-layer"
        :tab="tab"
      />

      <!-- App view (full-bleed in 'app' mode, left pane in 'split' mode) -->
      <div
        v-if="showAppLayer && tab.displayPaneId"
        :class="showSplit ? 'tab-split-app' : 'tab-workspace-layer tab-app-top'"
        :style="showSplit ? { flex: `0 0 ${appSplitRatio}%` } : undefined"
      >
        <PluginView :pane-id="tab.displayPaneId" :plugin="tab.plugin" />
      </div>

      <!-- Resizable splitter between App and Agent Terminals in split mode -->
      <div
        v-if="showSplit"
        class="tab-split-handle"
        :class="{ active: dragging }"
        role="separator"
        aria-orientation="vertical"
        aria-label="アプリと端末の比率を変更"
        @pointerdown="onSplitPointerDown"
        @pointermove="onSplitPointerMove"
        @pointerup="onSplitPointerUp"
        @pointercancel="onSplitPointerUp"
      />

      <!-- Terminal panes (visibility/inert preserve PTY measurable size when hidden; D11) -->
      <div
        v-if="!tab.nativeView"
        :class="[
          showSplit ? 'tab-split-work' : 'tab-workspace-layer',
          { 'tab-workspace-hidden': appOnly || !!tab.nativeView },
        ]"
        :inert="appOnly || !!tab.nativeView || undefined"
        :aria-hidden="appOnly || !!tab.nativeView || undefined"
        data-work-panes
      >
        <TerminalPane
          v-if="externalSplitPane"
          :key="externalSplitPane.id"
          :pane-id="externalSplitPane.id"
        />
        <PaneLayout
          v-else
          :workspace-id="tab.workspaceId"
          :tab-id="tab.id"
          :layout="tab.layout"
          :zoomed-pane-id="effectiveZoom"
          :follow-resize="followResize"
          :pane-frames="paneFrames"
        >
          <template #pane="{ paneId }">
            <PluginView v-if="session.panes.get(paneId)?.virtual" :pane-id="paneId" />
            <TerminalPane v-else :pane-id="paneId" />
          </template>
        </PaneLayout>
      </div>
    </div>
  </PaneFrame>
</template>

<style scoped>
.tab-workspace {
  position: relative;
  width: 100%;
  height: 100%;
  min-width: 0;
  min-height: 0;
}
.tab-workspace-split {
  display: flex;
  flex-direction: row;
}
.tab-workspace-layer {
  position: absolute;
  inset: 0;
}
.tab-app-top {
  z-index: 1;
}
.tab-workspace-hidden {
  visibility: hidden;
  pointer-events: none;
}
.tab-split-app {
  min-width: 240px;
  min-height: 0;
  height: 100%;
  overflow: hidden;
}
.tab-split-handle {
  flex: none;
  width: 5px;
  cursor: col-resize;
  background: var(--soda-menu-border, #44475a);
  touch-action: none;
  transition: background 0.12s ease;
}
.tab-split-handle:hover,
.tab-split-handle.active {
  background: var(--soda-accent, #62d8bd);
}
.tab-split-work {
  flex: 1;
  min-width: 220px;
  min-height: 0;
  height: 100%;
  overflow: hidden;
}
</style>
