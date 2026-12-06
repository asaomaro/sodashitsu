<script setup lang="ts">
import { computed, inject, provide, ref } from "vue";
import { DisplayHostKey, NativeCompositionKey } from "../injection.js";
import type { PluginTab } from "@sodashitsu/protocol";
import {useSettingsStore} from "../store/settings.js";
import { useDisplayStore } from "../store/display.js";
import { useSessionStore } from "../store/session.js";
import { displayLabel } from "../display/displayLabel.js";
import DisplayFrame from "./DisplaySurface.vue";
import {primaryFace} from '../../../../../src/app-views';
import {faceInfo} from '../display/faceInfo.js';
import {useViewStore} from '../store/view.js';
import DisplayScriptMark from "./DisplayScriptMark.vue";
import WorkspaceView from "./WorkspaceView.vue";

const props = defineProps<{ paneId: string; plugin?: PluginTab; mobile?:boolean }>();
const native=inject(NativeCompositionKey,null),view=useViewStore();
const root = ref<HTMLElement | null>(null);
const parentHost = inject(DisplayHostKey, null);
// An app display has no visible terminal to return to. Refreshing a script
// frame or leaving its input mode must keep the user's chosen perspective.
if (parentHost) {
  const focusApp = () => { if (root.value?.isConnected) root.value.focus({ preventScroll: true }); };
  provide(DisplayHostKey, { ...parentHost, focusTerminal: focusApp, focusSelectedTerminal: focusApp });
}
const displays = useDisplayStore();
const appKey=computed(()=>{void native?.apps.revision.value;const pane=native?.client.state?.snapshot.workspaces.flatMap(w=>w.tabs).flatMap(t=>t.panes).find(p=>p.id===props.paneId);return pane?.content.kind==='app'?pane.content.binding.extension_key:undefined;});
const face=computed(()=>{
  void native?.apps.revision.value;void displays.infos;
  const document=native?.client.state;
  const workspace=document?.snapshot.workspaces.find(w=>w.id===view.workspaceId);
  const tab=workspace?.tabs.find(t=>t.id===view.tabId);
  const pane=tab?.panes.find(p=>p.id===props.paneId);
  if(!native||!workspace||!tab||!pane || pane.content.kind!=='app')return null;
  return primaryFace(native.apps.catalog.catalog,workspace.id,tab.id,pane,native.faceClient.views,props.mobile===true,useSettingsStore().displayScriptEnabled===true);
});
const builtin=computed(()=>{
 void native?.workspaceRevision.value;
 const document=native?.client.state,workspace=document?.snapshot.workspaces.find(w=>w.id===view.workspaceId),tab=workspace?.tabs.find(t=>t.id===view.tabId),pane=tab?.panes.find(p=>p.id===props.paneId);
 return workspace?.project_dir&&tab?.app_perspective==='app'&&pane?.content.kind==='app'&&pane.content.binding.extension_key==='builtin:workspace' ? {workspace:workspace.id,tab:tab.id,id:pane.content.binding.id} : null;
});
const info=computed(()=>face.value?.entry ? faceInfo(face.value.entry.metadata) : null);
function directCurrent():boolean {
  const entry=face.value?.entry, current=info.value;
  const tab=useSessionStore().tabs.get(view.tabId ?? '');
  return !!entry && !!current && tab?.nativeApp?.paneId===props.paneId && tab.nativeApp.perspective==='app'
    && entry.metadata.id===current.id && entry.metadata.version===current.version
    && entry.metadata.owner.scope!=='pane' && entry.metadata.format==='script-html';
}
const content = computed(() => info.value ? displays.contents.get(info.value.id) : undefined);
</script>

<template>
  <section ref="root" tabindex="-1" class="plugin-view" data-plugin-view :data-mobile-view="mobile || undefined" :data-plugin="appKey" :data-display-root="info?.id">
    <WorkspaceView v-if="builtin" :key="`${builtin.id}:${native?.workspaceEpoch.value ?? 0}`" :workspace-id="builtin.workspace" :tab-id="builtin.tab" :owner-id="builtin.id" kind="development" />
    <header v-else-if="info" class="plugin-view-head" data-display-chrome>
      <span>{{ displayLabel(info) }}</span>
      <DisplayScriptMark :info="info" part="mark" :main="directCurrent()" />
      <DisplayScriptMark :info="info" part="button" :main="directCurrent()" />
      <DisplayScriptMark :info="info" part="end" :main="directCurrent()" />
    </header>
    <DisplayFrame v-if="info && !builtin" :key="info.id" :info="info" :content="content" main :direct-check="directCurrent" />
    <div v-else-if="!builtin" class="plugin-view-empty" role="status">
      {{ face?.reason ?? 'アプリの情報を確認しています。' }}
    </div>
  </section>
</template>

<style scoped>
.plugin-view { display:flex; flex-direction:column; width:100%; height:100%; min-height:0; background:var(--soda-bg); }
.plugin-view-head { display:flex; gap:8px; align-items:center; padding:4px 10px; flex:none; border-bottom:1px solid var(--soda-menu-border); font-size:12px; }
.plugin-view-head span { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.plugin-view :deep(.display-frame-wrap) { flex:1; min-height:0; }
.plugin-view-empty { padding:24px; }
</style>
