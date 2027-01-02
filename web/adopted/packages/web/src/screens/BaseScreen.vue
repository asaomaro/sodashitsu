<script setup lang="ts">
/**
 * 基本画面（tab バーと pane の領域＋PJ標準機能［ファイル／Git］）。
 * **ほかの画面が出ている間も、描かれたまま・大きさを保つ**（D11）。
 */
import ViewerTabView from "../components/ViewerTabView.vue";
import { useViewerTabsStore } from "../store/viewerTabs.js";
import { computed } from "vue";
import NativeTabView from "../components/NativeTabView.vue";
import TabBar from "../components/TabBar.vue";
import TabWorkspace from "../components/TabWorkspace.vue";
import TabViews from "../components/TabViews.vue";
import WorkspaceView from "../components/WorkspaceView.vue";
import { useMachinesStore } from "../store/machines.js";
import { useNormalSessionStore } from "../store/normalSession.js";
import { useSettingsStore } from "../store/settings.js";
import { useViewStore } from "../store/view.js";
import {
  pjGitSubView,
  pjSplitView,
  pjViewMode,
  setPjViewMode,
  togglePjSplitView,
} from "../store/pjPanel.js";

const session = useNormalSessionStore();
const viewers = useViewerTabsStore();
const machines = useMachinesStore();
const view = useViewStore();
const settings = useSettingsStore();

const previewTabs = computed(() =>
  [...session.tabs.values()]
    .filter((tab) => tab.nativeView === "web-preview")
    .sort((a, b) => a.id.localeCompare(b.id)),
);
const currentTab = computed(() => (view.tabId ? session.tabs.get(view.tabId) : undefined));
const currentWorkspace = computed(() =>
  view.workspaceId ? session.workspaces.get(view.workspaceId) : undefined,
);
const pjOverlayActive = computed(() => pjViewMode.value !== "terminal" && !viewers.active);
const hideTerminal = computed(() => !!viewers.active || (pjOverlayActive.value && !pjSplitView.value));

function openProjectFolderDialog(): void {
  if (!view.workspaceId) return;
  view.openDialogWithContext({
    kind: "projectFolder",
    workspaceId: view.workspaceId,
    currentPath: currentWorkspace.value?.projectDir ?? "",
  });
}
</script>

<template>
  <div class="base-screen">
    <TabBar view-actions />
    <TabViews v-if="currentTab && !viewers.active" :tab="currentTab" />
    <div
      class="app-panes"
      :class="{
        'app-panes-outer-borders': settings.paneOuterBorders,
        'app-panes-pj-split': pjOverlayActive && pjSplitView,
      }"
    >
      <div class="terminal-stage-wrap">
        <TabWorkspace
          v-if="currentTab && view.workspaceId"
          :tab="currentTab"
          :active="!hideTerminal"
          :style="hideTerminal ? { visibility: 'hidden' } : undefined"
          :inert="hideTerminal"
          follow-resize
          pane-frames
        />
        <NativeTabView
          v-for="tab in previewTabs"
          :key="tab.id"
          :tab="tab"
          class="native-preview-layer"
          :style="{ visibility: currentTab?.id === tab.id && !hideTerminal ? 'visible' : 'hidden' }"
          :inert="currentTab?.id !== tab.id || hideTerminal"
        />
        <ViewerTabView
          v-for="tab in viewers.tabs
            .filter(
              (t) =>
                t.machineId === machines.selectedId &&
                (t.kind === 'web-preview' || t.id === viewers.active?.id),
            )
            .sort((a, b) => a.id.localeCompare(b.id))"
          :key="tab.id"
          :tab="tab"
          class="native-preview-layer"
          :style="{ visibility: viewers.active?.id === tab.id ? 'visible' : 'hidden' }"
          :inert="viewers.active?.id !== tab.id"
        />
      </div>

      <!-- PJ 標準機能: ファイルブラウザ / Git 表示 (builtin:workspace を廃止したネイティブ実装) -->
      <section
        v-if="pjOverlayActive && view.workspaceId"
        class="pj-feature-stage"
        :class="{ 'pj-feature-overlay': !pjSplitView }"
        data-pj-feature-stage
        :aria-label="pjViewMode === 'files' ? 'PJ ファイルブラウザ' : 'PJ Git 表示'"
      >
        <header class="pj-feature-head">
          <div class="pj-feature-title">
            <strong>{{ currentWorkspace?.label ?? "PJ" }}</strong>
            <span class="pj-feature-badge">{{ pjViewMode === "files" ? "ファイル" : "Git" }}</span>
            <small v-if="currentWorkspace?.projectDir" class="pj-feature-dir">{{ currentWorkspace.projectDir }}</small>
          </div>
          <div class="pj-feature-controls">
            <div v-if="pjViewMode === 'git'" class="pj-seg" role="group" aria-label="Git 表示切替">
              <button type="button" :aria-pressed="pjGitSubView === 'git-diff'" @click="pjGitSubView = 'git-diff'">変更差分</button>
              <button type="button" :aria-pressed="pjGitSubView === 'git-graph'" @click="pjGitSubView = 'git-graph'">履歴グラフ</button>
            </div>
            <button type="button" class="pj-ctrl-btn" :aria-pressed="pjSplitView" @click="togglePjSplitView">
              {{ pjSplitView ? "全幅表示" : "端末と並べる" }}
            </button>
            <button type="button" class="pj-ctrl-btn" @click="setPjViewMode('terminal')">端末へ戻る</button>
          </div>
        </header>

        <div v-if="!currentWorkspace?.projectDir" class="pj-no-folder">
          <p>この PJ には PJ フォルダが設定されていません。</p>
          <p class="pj-no-folder-sub">PJ フォルダを設定すると、ファイルブラウザ・検索・Git 差分・履歴グラフが利用できます。</p>
          <button type="button" class="pj-ctrl-btn pj-ctrl-primary" @click="openProjectFolderDialog">PJ フォルダを設定する</button>
        </div>
        <div v-else class="pj-feature-body">
          <WorkspaceView
            v-if="pjViewMode === 'files'"
            :key="`pj-files:${view.workspaceId}:${currentWorkspace.projectDir}`"
            :workspace-id="view.workspaceId"
            :tab-id="currentTab?.id ?? view.workspaceId"
            kind="development"
            standalone
          />
          <WorkspaceView
            v-else
            :key="`pj-git:${pjGitSubView}:${view.workspaceId}:${currentWorkspace.projectDir}`"
            :workspace-id="view.workspaceId"
            :tab-id="currentTab?.id ?? view.workspaceId"
            :kind="pjGitSubView"
            standalone
          />
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.app-panes {
  position: relative;
  display: flex;
  flex: 1;
  min-height: 0;
  min-width: 0;
}
.terminal-stage-wrap {
  position: relative;
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
}
.native-preview-layer {
  position: absolute;
  inset: 0;
}
.base-screen {
  display: flex;
  flex-direction: column;
  width: 100%;
  height: 100%;
  min-width: 0;
}
.pj-feature-stage {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
}
.pj-feature-overlay {
  position: absolute;
  inset: 0;
  z-index: 3;
}
.app-panes-pj-split .pj-feature-stage {
  flex: 1;
  border-left: 1px solid var(--soda-menu-border, #44475a);
}
.pj-feature-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
  padding: 7px 12px;
  background: var(--soda-menu-bg, #282a36);
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
  flex: none;
}
.pj-feature-title {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  font-size: 13px;
}
.pj-feature-badge {
  font-size: 11px;
  padding: 1px 7px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--soda-accent, #6070a1) 20%, transparent);
  color: var(--soda-fg);
}
.pj-feature-dir {
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.pj-feature-controls {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.pj-seg {
  display: inline-flex;
  gap: 2px;
  padding: 2px;
  border-radius: 7px;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
}
.pj-seg button,
.pj-ctrl-btn {
  font: inherit;
  font-size: 11.5px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 6px;
  padding: 4px 9px;
  cursor: pointer;
}
.pj-seg button {
  border: 0;
  background: transparent;
}
.pj-seg button[aria-pressed="true"],
.pj-ctrl-btn[aria-pressed="true"],
.pj-ctrl-primary {
  background: color-mix(in srgb, var(--soda-accent, #6070a1) 22%, var(--soda-menu-bg));
  border-color: var(--soda-accent, #6070a1);
  font-weight: 600;
}
.pj-feature-body {
  flex: 1;
  min-height: 0;
  min-width: 0;
  display: flex;
}
.pj-no-folder {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 24px;
  text-align: center;
}
.pj-no-folder-sub {
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg) 72%, transparent);
  margin: 0;
}
</style>
