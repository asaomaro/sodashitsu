<script setup lang="ts">
import type { ResizeObservation } from '../resize';
import { nextTick,onBeforeUnmount,onMounted,ref,watch } from 'vue';
import { resolveFaces,paneLayout } from '../display-pane-layout';
import type { LayoutPreferenceStore,Side,Dock } from '../display-layout-preferences';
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
const props=defineProps<{pane:Pane;appCatalog?:AppCatalog|null;workspaceId?:UUID;tabId?:UUID;appViews?:readonly ViewBinding[];status:PaneStatus|null;retainedRun?:UUID;active:boolean;blocked:boolean;displays?:readonly DisplayView[];displayManager?:DisplayClient;displayOperations?:readonly DisplayOperationView[];clipboardImages?:boolean;droppedFiles?:boolean;fileUnsupported?:boolean;fileOwner?:(pane:UUID,run:UUID)=>(()=>boolean)|null;terminalFiles?:(pane:UUID,run:UUID)=>TerminalFilePort|null;layoutPreferences?:LayoutPreferenceStore;layoutRevision?:number}>();
const emit=defineEmits<{activate:[UUID,boolean];input:[UUID,Uint8Array,(() => boolean)?];clipboardImage:[UUID,ClipboardImageInput];droppedFile:[UUID,DroppedFileInput];resize:[UUID,UUID,ResizeObservation];notice:[string];escapeUI:[];closeApp:[UUID];closeView:[UUID]}>();
const ordinary=computed(()=>props.workspaceId&&props.tabId?ordinaryFaces(props.appCatalog??null,props.workspaceId,props.tabId,props.pane,props.appViews??[],props.displays??[]):props.displays??[]);
const dimensions=ref({width:0,height:0}),cell=ref<readonly [number,number]|null>(null);
const sideSelection=ref<Partial<Record<Side,string>>>({}),compactSelection=ref<string|null>(null),menu=ref(false);
const faces=computed(()=>{void props.layoutRevision;return props.layoutPreferences?resolveFaces(ordinary.value,props.layoutPreferences):[];});
const layout=computed(()=>props.layoutPreferences?paneLayout(faces.value,dimensions.value.width,dimensions.value.height,cell.value,sideSelection.value,compactSelection.value,props.layoutPreferences,props.pane.content.kind==='terminal'):null);
function chooseFace(id:string){const face=faces.value.find(f=>f.entry.metadata.id===id);if(!face)return;compactSelection.value=id;if(face.placement!=='float'&&face.entry.metadata.kind==='panel')sideSelection.value={...sideSelection.value,[face.placement]:id};}
function toggleFace(id:string){const f=faces.value.find(item=>item.entry.metadata.id===id);if(!f||!props.layoutPreferences)return;props.layoutPreferences.setFace(f.entry.metadata,{collapsed:!f.collapsed});if(f.collapsed)chooseFace(id);}
function moveFace(id:string,placement:Dock){const f=faces.value.find(item=>item.entry.metadata.id===id);if(!f||!props.layoutPreferences)return;props.layoutPreferences.setFace(f.entry.metadata,{placement});chooseFace(id);if(placement!=='float'&&f.entry.metadata.kind==='panel')sideSelection.value={...sideSelection.value,[placement]:id};}
let ordinaryOwned=new Map<string,DisplayView['metadata']>();
watch(()=>[faces.value,layout.value] as const,([rows,plan])=>{if(!props.displayManager||!plan)return;
 const previous=ordinaryOwned;ordinaryOwned=new Map(rows.map(f=>[f.entry.metadata.id,f.entry.metadata]));
 for(const [id,target] of previous)if(!ordinaryOwned.has(id))props.displayManager.releaseOrdinary(target);
 for(const f of rows)props.displayManager.ordinary(f.entry.metadata,f.collapsed,plan.visible.has(f.entry.metadata.id)&&!f.collapsed);
}, {flush:'sync',immediate:true});
const paneViews=computed(()=>props.appViews?.filter(view=>view.target==='pane'&&view.pane_id===props.pane.id)??[]);
const narrow=ref<boolean|null>(null),heading=ref<HTMLButtonElement>(),surface=ref<HTMLElement>(),layoutElement=ref<HTMLElement>(),primary=ref<InstanceType<typeof AppPrimary>>();let widthObserver:ResizeObserver|null=null;
onMounted(()=>{widthObserver=new ResizeObserver(entries=>{for(const entry of entries){if(entry.target===surface.value)narrow.value=entry.contentRect.width<520;if(entry.target===layoutElement.value)dimensions.value={width:entry.contentRect.width,height:entry.contentRect.height};}});if(surface.value)widthObserver.observe(surface.value);if(layoutElement.value)widthObserver.observe(layoutElement.value);});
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
function resize(observation:ResizeObservation){const [cols,rows,w,h]=observation.size;if(cols>0&&rows>0&&w>0&&h>0)cell.value=[w/cols,h/rows];const run=props.status?.run_id;if(run)emit('resize',props.pane.id,run,observation);}
defineExpose({apply,focus,focusHeading:()=>heading.value?.focus(),fit:()=>terminal.value?.fit(),selectAll:()=>terminal.value?.selectAll(),get ready(){return terminal.value?.ready??false;}});
onBeforeUnmount(()=>{disposed=true;widthObserver?.disconnect();for(const target of ordinaryOwned.values())props.displayManager?.releaseOrdinary(target);ordinaryOwned.clear();});
</script>
<template>
 <section ref="surface" :id="`layout-${pane.id}`" class="pane-surface" :data-pane-id="pane.id" :data-active="active?'true':'false'" :aria-label="`${pane.content.kind==='app'?'アプリ':'端末'} ${pane.id.slice(0,8)}`" @pointerdown.capture="activate" @focusin.capture="activate">
  <div class="pane-heading"><button ref="heading" class="quiet" :aria-pressed="active" :aria-label="`${pane.content.kind==='app'?'アプリ':'端末'} ${pane.id.slice(0,8)} を選択`" :disabled="blocked" @click="emit('activate',pane.id,true)"><span>{{title||paneCaption(pane)}}</span><small>{{pane.id.slice(0,8)}}{{active?' · 入力先':''}}</small></button><button v-if="faces.length" type="button" class="quiet" :disabled="blocked" :aria-expanded="menu" @click="menu=!menu">表示面</button><span class="pane-state">{{pane.content.kind==='app'?'アプリ':status?.status==='running'?'稼働中':status?.status==='exited'?'終了':status?.status==='failed'?'エラー':status?'停止中':'取得中'}}</span></div>
  <div v-if="menu" class="display-layout-menu" @keydown.esc.stop.prevent="menu=false" @paste.stop>
   <div v-for="face in faces" :key="face.entry.metadata.id"><strong>{{face.entry.metadata.title||face.entry.metadata.name}}</strong>
    <button type="button" :disabled="blocked" @click="toggleFace(face.entry.metadata.id)">{{face.collapsed?'開く':'たたむ'}}</button>
    <label>場所 <select :value="face.placement" :disabled="blocked" @change="moveFace(face.entry.metadata.id,($event.target as HTMLSelectElement).value as Dock)"><option v-for="side in (face.entry.metadata.kind==='panel'?['left','right','top','bottom','float']:['top','bottom'])" :key="side" :value="side">{{side}}</option></select></label>
    <button type="button" :disabled="blocked" @click="layoutPreferences?.clearFace(face.entry.metadata)">面の設定を消去</button>
    <template v-if="face.entry.metadata.kind==='panel'&&face.placement!=='float'"><label>側の大きさ <input type="number" min="96" max="8192" :value="layoutPreferences?.side(face.entry.metadata,face.placement)?.size??face.entry.metadata.size" :disabled="blocked" @change="layoutPreferences?.setSide(face.entry.metadata,face.placement as Side,Number(($event.target as HTMLInputElement).value))"></label><button type="button" :disabled="blocked" @click="layoutPreferences?.clearSide(face.entry.metadata,face.placement as Side)">側の大きさを消去</button></template>
   </div><p v-if="layoutPreferences?.unsaved" role="status">保存できませんでした。この画面だけに適用しています。</p>
  </div>
  <div class="app-regions pane-app-regions"><div class="app-region-center">
  <div ref="layoutElement" class="ordinary-layout" :class="{'ordinary-compact':layout?.compact,'ordinary-compact-terminal':layout?.compact&&pane.content.kind==='terminal'}" :style="layout&&!layout.compact?{'--left':`${layout.sizes.left}px`,'--right':`${layout.sizes.right}px`,'--top':`${layout.sizes.top}px`,'--bottom':`${layout.sizes.bottom}px`}:undefined">
   <div class="pane-terminal ordinary-terminal">
  <TerminalPane v-if="pane.content.kind==='terminal'&&displayedRun" ref="terminal" :key="displayedRun" :enabled="active&&status?.status==='running'" :resizable="status?.status==='running'" :blocked="blocked" :clipboard-images="clipboardImages" :dropped-files="droppedFiles && status?.status==='running'" :file-unsupported="fileUnsupported" :file-owner="run=>fileOwner?.(pane.id,run)??null" :terminal-files="run=>terminalFiles?.(pane.id,run)??null" @input="(bytes,guard)=>emit('input',pane.id,bytes,guard)" @clipboard-image="request=>emit('clipboardImage',pane.id,request)" @dropped-file="request=>emit('droppedFile',pane.id,request)" @resize="resize" @notice="code=>emit('notice',code)" @escape-u-i="emit('escapeUI')" />
  <AppPrimary v-else-if="pane.content.kind==='app'&&displayManager&&workspaceId&&tabId" ref="primary" :face="narrow===null?{title:'アプリ',entry:null,reason:'表示領域を確認しています。'}:primaryFace(appCatalog??null,workspaceId,tabId,pane,displays??[],narrow,exactJSONSupported())" :manager="displayManager" :operations="displayOperations" :blocked="blocked" @close="emit('closeApp',pane.id)" /><div v-else-if="pane.content.kind==='app'" class="pane-empty">接続先ではアプリを表示できません。</div>
  <div v-else class="pane-empty">{{status?'端末は停止しています。入力先に選び、起動してください。':'端末の状態を取得しています。'}}</div>
   </div>
   <template v-if="displayManager&&layout">
    <div v-for="edge in ['top','bottom']" :key="edge" class="ordinary-bands" :data-edge="edge">
     <div v-for="face in faces.filter(f=>f.entry.metadata.kind==='band'&&f.placement===edge)" :key="face.entry.metadata.id" :class="{'ordinary-face-hidden':!layout.visible.has(face.entry.metadata.id)}"><DisplaySurface :entry="face.entry" :manager="displayManager" :operations="displayOperations??[]" :blocked="blocked" :collapsed="face.collapsed" :visible="layout.visible.has(face.entry.metadata.id)" @toggle="toggleFace(face.entry.metadata.id)" /></div>
    </div>
    <div v-for="face in faces.filter(f=>f.entry.metadata.kind==='panel')" :key="face.entry.metadata.id" class="ordinary-face" :data-placement="face.placement" data-kind="panel" :class="{'ordinary-face-hidden':!layout.visible.has(face.entry.metadata.id)}">
     <DisplaySurface :entry="face.entry" :manager="displayManager" :operations="displayOperations??[]" :blocked="blocked" :collapsed="face.collapsed" :visible="layout.visible.has(face.entry.metadata.id)" @toggle="toggleFace(face.entry.metadata.id)" />
    </div>
   </template>
  </div>
  <div v-if="faces.length" class="display-tray" aria-label="表示面の一覧">
   <button v-for="face in faces" :key="face.entry.metadata.id" type="button" class="quiet" :disabled="blocked" :aria-pressed="layout?.visible.has(face.entry.metadata.id)" @click="face.collapsed?toggleFace(face.entry.metadata.id):chooseFace(face.entry.metadata.id)">{{face.entry.metadata.title||face.entry.metadata.name}}</button>
  </div>
  </div><div v-for="placement in placements" :key="placement" class="app-region" :data-placement="placement"><template v-if="displayManager&&workspaceId&&tabId"><AppViewHost v-for="view in paneViews.filter(view=>view.placement===placement)" :key="view.id" :face="viewFace(appCatalog??null,workspaceId,tabId,view,displays??[],exactJSONSupported())" :placement="placement" :manager="displayManager" :operations="displayOperations" :blocked="blocked" @close="emit('closeView',view.id)" /></template></div></div>
 </section>
</template>
