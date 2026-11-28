<script setup lang="ts">
import type { ResizeObservation } from '../resize';
import { nextTick,onBeforeUnmount,onMounted,ref } from 'vue';
import { paneCaption,type Pane,type PaneStatus,type Snapshot,type UUID } from '../protocol';
import {primaryFace,viewFace,ordinaryFaces} from '../app-views';
import {placements,type AppCatalog} from '../apps';
import type {ViewBinding} from '../protocol';
import AppPrimary from './AppPrimary.vue';
import AppViewHost from './AppViewHost.vue';
import {exactJSONSupported} from '../display-frame/protocol';
import TerminalPane from './TerminalPane.vue';
import type { TerminalFilePort } from '../terminal-file-api';
import DisplaySurface from './DisplaySurface.vue';
import type { DisplayClient, DisplayView } from '../display-client';
import type { DisplayOperationView } from '../display-operations';
import type { ClipboardImageInput } from '../clipboard-image';
import type { DroppedFileInput } from '../dropped-file';
import { computed } from 'vue';
const props=defineProps<{pane:Pane;appCatalog?:AppCatalog|null;workspaceId?:UUID;tabId?:UUID;appViews?:readonly ViewBinding[];status:PaneStatus|null;retainedRun?:UUID;active:boolean;blocked:boolean;displays?:readonly DisplayView[];displayManager?:DisplayClient;displayOperations?:readonly DisplayOperationView[];clipboardImages?:boolean;droppedFiles?:boolean;fileUnsupported?:boolean;fileOwner?:(pane:UUID,run:UUID)=>(()=>boolean)|null;terminalFiles?:(pane:UUID,run:UUID)=>TerminalFilePort|null}>();
const emit=defineEmits<{activate:[UUID,boolean];input:[UUID,Uint8Array,(() => boolean)?];clipboardImage:[UUID,ClipboardImageInput];droppedFile:[UUID,DroppedFileInput];resize:[UUID,UUID,ResizeObservation];notice:[string];escapeUI:[];closeApp:[UUID];closeView:[UUID]}>();
const ordinary=computed(()=>props.workspaceId&&props.tabId?ordinaryFaces(props.appCatalog??null,props.workspaceId,props.tabId,props.pane,props.appViews??[],props.displays??[]):props.displays??[]);
const bands=computed(()=>ordinary.value.filter(view=>view.metadata.kind==='band'));
const panels=computed(()=>ordinary.value.filter(view=>view.metadata.kind==='panel'));
const paneViews=computed(()=>props.appViews?.filter(view=>view.target==='pane'&&view.pane_id===props.pane.id)??[]);
const narrow=ref<boolean|null>(null),heading=ref<HTMLButtonElement>(),surface=ref<HTMLElement>(),primary=ref<InstanceType<typeof AppPrimary>>();let widthObserver:ResizeObserver|null=null;
onMounted(()=>{widthObserver=new ResizeObserver(entries=>{narrow.value=(entries[0]?.contentRect.width??1000)<520;});if(surface.value)widthObserver.observe(surface.value);});
const terminal=ref<InstanceType<typeof TerminalPane>>(),title=ref('');let disposed=false;
const displayedRun = computed(() => props.status ? props.status.run_id : props.retainedRun);

async function apply(snapshot:Snapshot,current:()=>boolean):Promise<boolean>{
 await nextTick();const view=terminal.value;
 const owns=()=>current()&&!disposed&&view===terminal.value&&props.pane.content.kind==='terminal'&&snapshot.header.pane_id===props.pane.id&&snapshot.header.run_id===props.status?.run_id;
 if(!view||!owns())return false;
 title.value=snapshot.header.metadata.title;
 return await view.apply(snapshot,owns)&&owns();
}
function activate(){if(!props.active&&!props.blocked)emit('activate',props.pane.id,false);}
function focus(){if(props.pane.content.kind==='app')primary.value?.focus();else terminal.value?.focus();}
function resize(observation:ResizeObservation){const run=props.status?.run_id;if(run)emit('resize',props.pane.id,run,observation);}
defineExpose({apply,focus,focusHeading:()=>heading.value?.focus(),fit:()=>terminal.value?.fit(),selectAll:()=>terminal.value?.selectAll(),get ready(){return terminal.value?.ready??false;}});
onBeforeUnmount(()=>{disposed=true;widthObserver?.disconnect();});
</script>
<template>
 <section ref="surface" :id="`layout-${pane.id}`" class="pane-surface" :data-pane-id="pane.id" :data-active="active?'true':'false'" :aria-label="`${pane.content.kind==='app'?'アプリ':'端末'} ${pane.id.slice(0,8)}`" @pointerdown.capture="activate" @focusin.capture="activate">
  <div class="pane-heading"><button ref="heading" class="quiet" :aria-pressed="active" :aria-label="`${pane.content.kind==='app'?'アプリ':'端末'} ${pane.id.slice(0,8)} を選択`" :disabled="blocked" @click="emit('activate',pane.id,true)"><span>{{title||paneCaption(pane)}}</span><small>{{pane.id.slice(0,8)}}{{active?' · 入力先':''}}</small></button><span class="pane-state">{{pane.content.kind==='app'?'アプリ':status?.status==='running'?'稼働中':status?.status==='exited'?'終了':status?.status==='failed'?'エラー':status?'停止中':'取得中'}}</span></div>
  <div class="app-regions pane-app-regions"><div class="app-region-center">
  <div v-if="displayManager&&bands.length" class="display-bands"><DisplaySurface v-for="entry in bands" :key="entry.metadata.id" :entry="entry" :manager="displayManager" :operations="displayOperations??[]" :blocked="blocked" /></div>
  <div class="pane-content" :class="{'has-display-panels':panels.length>0}">
  <div class="pane-terminal">
  <TerminalPane v-if="pane.content.kind==='terminal'&&displayedRun" ref="terminal" :key="displayedRun" :enabled="active&&status?.status==='running'" :resizable="status?.status==='running'" :blocked="blocked" :clipboard-images="clipboardImages" :dropped-files="droppedFiles && status?.status==='running'" :file-unsupported="fileUnsupported" :file-owner="run=>fileOwner?.(pane.id,run)??null" :terminal-files="run=>terminalFiles?.(pane.id,run)??null" @input="(bytes,guard)=>emit('input',pane.id,bytes,guard)" @clipboard-image="request=>emit('clipboardImage',pane.id,request)" @dropped-file="request=>emit('droppedFile',pane.id,request)" @resize="resize" @notice="code=>emit('notice',code)" @escape-u-i="emit('escapeUI')" />
  <AppPrimary v-else-if="pane.content.kind==='app'&&displayManager&&workspaceId&&tabId" ref="primary" :face="narrow===null?{title:'アプリ',entry:null,reason:'表示領域を確認しています。'}:primaryFace(appCatalog??null,workspaceId,tabId,pane,displays??[],narrow,exactJSONSupported())" :manager="displayManager" :operations="displayOperations" :blocked="blocked" @close="emit('closeApp',pane.id)" /><div v-else-if="pane.content.kind==='app'" class="pane-empty">接続先ではアプリを表示できません。</div>
  <div v-else class="pane-empty">{{status?'端末は停止しています。入力先に選び、起動してください。':'端末の状態を取得しています。'}}</div>
  </div>
  <aside v-if="displayManager&&panels.length" class="display-panels" aria-label="拡張のパネル" :style="{width:`${Math.max(...panels.map(entry=>entry.metadata.size))}px`}"><DisplaySurface v-for="entry in panels" :key="entry.metadata.id" :entry="entry" :manager="displayManager" :operations="displayOperations??[]" :blocked="blocked" /></aside>
  </div>
  </div><div v-for="placement in placements" :key="placement" class="app-region" :data-placement="placement"><template v-if="displayManager&&workspaceId&&tabId"><AppViewHost v-for="view in paneViews.filter(view=>view.placement===placement)" :key="view.id" :face="viewFace(appCatalog??null,workspaceId,tabId,view,displays??[],exactJSONSupported())" :placement="placement" :manager="displayManager" :operations="displayOperations" :blocked="blocked" @close="emit('closeView',view.id)" /></template></div></div>
 </section>
</template>
