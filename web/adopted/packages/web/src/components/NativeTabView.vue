<script setup lang="ts">
import { computed, inject } from "vue";
import { ActionDispatcherKey } from "../injection.js";
import type { Tab } from "@sodashitsu/protocol";
import { useMachinesStore } from "../store/machines.js";
import NativeWebPreviewMount from "./NativeWebPreviewMount.vue";
import { useViewStore } from "../store/view.js";
import { useViewerTabsStore } from "../store/viewerTabs.js";
import RemoteDesktopWindow from "./RemoteDesktopWindow.vue";
import DesktopCdpView from "./DesktopCdpView.vue";
const props = defineProps<{ tab: Tab }>();
const machines = useMachinesStore();
const view = useViewStore(), viewers = useViewerTabsStore();
const machineLabel = computed(() => machines.sections.find(m => m.id === machines.selectedId)?.label ?? machines.selectedId);
const actions = inject(ActionDispatcherKey, undefined);
</script>
<template>
  <div class="native-tab-view" :data-native-tab="tab.nativeView" @keydown.stop @keyup.stop>
    <NativeWebPreviewMount v-if="tab.nativeView === 'web-preview'" :tab-id="tab.id" :workspace-id="tab.workspaceId" :fallback-pane-id="tab.focusedPaneId" :active="view.tabId === tab.id && !viewers.active && view.screen === 'base'" />
    <RemoteDesktopWindow :key="machines.selectedId" v-else-if="tab.nativeView === 'desktop' && machines.selectedId !== 'local'" embedded :machine-id="machines.selectedId" :label="machineLabel" @close="actions?.closeTabById(tab.id)" />
    <p v-else-if="tab.nativeView === 'desktop'" role="status">デスクトップは操作側のSodashitsuで外部マシンを選択して利用してください。</p>
    <DesktopCdpView v-else-if="tab.nativeView === 'vscode'" :machine-id="machines.selectedId" :machine-label="machineLabel" :enabled="true" />
  </div>
</template>
<style scoped>
.native-tab-view { display:flex; flex-direction:column; overflow:hidden; width:100%; height:100%; min-width:0; min-height:0; }
.native-tab-view > * { flex:1; min-height:0; }
</style>
