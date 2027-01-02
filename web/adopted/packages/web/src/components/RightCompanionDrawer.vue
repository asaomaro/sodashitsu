<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { useNormalSessionStore } from "../store/normalSession.js";
import { useSeenStore, displayStateFor } from "../store/seen.js";
import { useViewStore } from "../store/view.js";
import {
  closeAllDrawers,
  openRightPanel,
  rightPanelTab,
  rightPanelWidth,
  setRightPanelWidth,
  type RightPanelTab,
} from "../store/pjPanel.js";
import CaptainPanel from "./CaptainPanel.vue";
import InboxPanel from "./InboxPanel.vue";
import BoardScreen from "../screens/BoardScreen.vue";

const view = useViewStore();
const session = useNormalSessionStore();
const seen = useSeenStore();

const dragging = ref(false);
let startX = 0;
let startWidth = 390;

const blockedCount = computed(() => {
  let n = 0;
  for (const pane of session.panes.values()) {
    if (!pane.agent) continue;
    const st = displayStateFor(pane.agent, seen.getSeenSeq(pane.agent.instanceId, pane.agent.serverSeenSeq));
    if (st === "blocked") n++;
  }
  return n;
});

function expandActiveToFull(): void {
  const tab = rightPanelTab.value;
  if (!tab) return;
  closeAllDrawers();
  view.setScreen(tab);
}

function selectTab(tab: RightPanelTab): void {
  openRightPanel(tab);
}

function onPointerDown(ev: PointerEvent): void {
  dragging.value = true;
  startX = ev.clientX;
  startWidth = rightPanelWidth.value;
  (ev.currentTarget as HTMLElement).setPointerCapture(ev.pointerId);
}
function onPointerMove(ev: PointerEvent): void {
  if (!dragging.value) return;
  const delta = startX - ev.clientX;
  setRightPanelWidth(startWidth + delta);
}
function onPointerUp(ev: PointerEvent): void {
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
  <aside
    class="right-companion-drawer"
    :style="{ width: `min(${rightPanelWidth}px, 55vw)` }"
    data-right-companion
    :data-captain-drawer="rightPanelTab === 'captain' ? '' : undefined"
    :data-inbox-drawer="rightPanelTab === 'inbox' ? '' : undefined"
    :data-board-drawer="rightPanelTab === 'board' ? '' : undefined"
    aria-label="右サイドバー"
  >
    <div
      class="rc-resize-handle"
      :class="{ active: dragging }"
      role="separator"
      aria-orientation="vertical"
      aria-label="右サイドバーの幅を変更"
      @pointerdown="onPointerDown"
      @pointermove="onPointerMove"
      @pointerup="onPointerUp"
      @pointercancel="onPointerUp"
    />
    <header class="rc-tabs-bar">
      <div class="rc-tabs" role="tablist" aria-label="伴走パネル切替">
        <button
          type="button"
          class="rc-tab"
          role="tab"
          :aria-selected="rightPanelTab === 'captain'"
          @click="selectTab('captain')"
        >
          船長
        </button>
        <button
          type="button"
          class="rc-tab"
          role="tab"
          :aria-selected="rightPanelTab === 'inbox'"
          @click="selectTab('inbox')"
        >
          要対応
          <span v-if="blockedCount > 0" class="rc-badge">{{ blockedCount }}</span>
        </button>
        <button
          type="button"
          class="rc-tab"
          role="tab"
          :aria-selected="rightPanelTab === 'board'"
          @click="selectTab('board')"
        >
          連絡板
        </button>
      </div>
      <div class="rc-actions">
        <button
          type="button"
          class="rc-icon-btn"
          title="全画面で開く"
          aria-label="全画面で開く"
          @click="expandActiveToFull"
        >
          全画面
        </button>
        <button
          type="button"
          class="rc-icon-btn"
          title="右サイドバーを閉じる"
          aria-label="閉じる"
          @click="closeAllDrawers"
        >
          ×
        </button>
      </div>
    </header>
    <div class="rc-body">
      <CaptainPanel v-if="rightPanelTab === 'captain'" drawer />
      <InboxPanel v-else-if="rightPanelTab === 'inbox'" drawer />
      <BoardScreen v-else-if="rightPanelTab === 'board'" drawer />
    </div>
  </aside>
</template>

<style scoped>
.right-companion-drawer {
  position: relative;
  flex: none;
  display: flex;
  flex-direction: column;
  min-height: 0;
  min-width: 260px;
  border-left: 1px solid var(--soda-menu-border, #44475a);
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
  z-index: 3;
}
.rc-resize-handle {
  position: absolute;
  top: 0;
  bottom: 0;
  left: -4px;
  width: 8px;
  cursor: col-resize;
  z-index: 5;
  touch-action: none;
}
.rc-resize-handle:hover,
.rc-resize-handle.active {
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 45%, transparent);
}
.rc-tabs-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 75%, var(--soda-bg, #1e1f29));
  flex: none;
}
.rc-tabs {
  display: flex;
  align-items: center;
  gap: 3px;
  min-width: 0;
}
.rc-tab {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font: inherit;
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 68%, transparent);
  background: transparent;
  border: 1px solid transparent;
  border-radius: 6px;
  padding: 4px 9px;
  cursor: pointer;
  white-space: nowrap;
}
.rc-tab:hover {
  color: var(--soda-fg, #f8f8f2);
  background: color-mix(in srgb, var(--soda-fg, #f8f8f2) 6%, transparent);
}
.rc-tab[aria-selected="true"] {
  color: var(--soda-fg, #f8f8f2);
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 18%, var(--soda-bg, #1e1f29));
  border-color: color-mix(in srgb, var(--soda-accent, #62d8bd) 45%, transparent);
  font-weight: 600;
}
.rc-badge {
  font-size: 10px;
  font-weight: 700;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--soda-warn-fg, #e3b85f);
  color: #111;
  line-height: 15px;
}
.rc-actions {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}
.rc-icon-btn {
  font: inherit;
  font-size: 11.5px;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 78%, transparent);
  background: transparent;
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 6px;
  padding: 3px 8px;
  cursor: pointer;
  white-space: nowrap;
}
.rc-icon-btn:hover {
  color: var(--soda-fg, #f8f8f2);
  background: var(--soda-menu-hover-bg, #343746);
}
.rc-body {
  flex: 1;
  min-height: 0;
  min-width: 0;
  overflow: hidden;
}
</style>
