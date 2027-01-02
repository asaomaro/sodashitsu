<script setup lang="ts">
import { computed } from "vue";
import type { ViewerTab } from "@sodashitsu/protocol";
import { useMachinesStore } from "../store/machines.js";
import { useViewerTabsStore } from "../store/viewerTabs.js";
import NativeWebPreviewMount from "./NativeWebPreviewMount.vue";
import { useViewStore } from "../store/view.js";
import RemoteDesktopWindow from "./RemoteDesktopWindow.vue";
import DesktopCdpView from "./DesktopCdpView.vue";
const props = defineProps<{ tab: ViewerTab; standalone?: boolean; active?: boolean }>();
const machines = useMachinesStore(),
  tabs = useViewerTabsStore(),
  view = useViewStore();
const label = computed(
  () => machines.sections.find((m) => m.id === props.tab.machineId)?.label ?? props.tab.machineId,
);
const isActive = computed(() =>
  props.standalone
    ? (props.active ?? true) && view.screen === "apps"
    : tabs.active?.id === props.tab.id && view.screen === "base" && view.workspaceId === props.tab.workspaceId,
);
</script>
<template>
  <div
    class="viewer-tab-view"
    :data-viewer-tab="tab.id"
    :data-native-tab="tab.kind"
    tabindex="-1"
    @keydown.stop
    @keyup.stop
  >
    <NativeWebPreviewMount v-if="tab.kind === 'web-preview'" :tab-id="tab.id" :workspace-id="tab.workspaceId" fallback-pane-id="" :active="isActive" />
    <RemoteDesktopWindow :key="tab.machineId"
      v-else-if="tab.kind === 'desktop' && isActive"
      embedded
      :machine-id="tab.machineId"
      :label="label"
      @close="tabs.remove(tab.id)"
    />
    <DesktopCdpView v-else-if="tab.kind === 'vscode'" :machine-id="tab.machineId" :machine-label="label" :enabled="isActive" />
  </div>
</template>
<style scoped>
.viewer-tab-view {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  height: 100%;
  width: 100%;
  overflow: hidden;
}
.viewer-tab-view > * {
  flex: 1;
  min-height: 0;
}
</style>
