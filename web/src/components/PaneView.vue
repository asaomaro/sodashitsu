<script setup lang="ts">
import { nextTick,onBeforeUnmount,ref } from 'vue';
import { paneCaption,type Pane,type PaneStatus,type Snapshot,type UUID } from '../protocol';
import TerminalPane from './TerminalPane.vue';
import DisplaySurface from './DisplaySurface.vue';
import type { DisplayClient, DisplayView } from '../display-client';
import type { DisplayOperationView } from '../display-operations';
import { computed } from 'vue';
const props=defineProps<{pane:Pane;status:PaneStatus|null;active:boolean;blocked:boolean;displays?:readonly DisplayView[];displayManager?:DisplayClient;displayOperations?:readonly DisplayOperationView[]}>();
const emit=defineEmits<{activate:[UUID,boolean];input:[UUID,Uint8Array];resize:[UUID,UUID,number,number,number,number];notice:[string];escapeUI:[]}>();
const bands=computed(()=>props.displays?.filter(view=>view.metadata.kind==='band')??[]);
const panels=computed(()=>props.displays?.filter(view=>view.metadata.kind==='panel')??[]);
const terminal=ref<InstanceType<typeof TerminalPane>>(),title=ref('');let disposed=false;
async function apply(snapshot:Snapshot):Promise<boolean>{
 await nextTick();const view=terminal.value;
 if(props.pane.content.kind!=='terminal'||disposed||!view||snapshot.header.pane_id!==props.pane.id||snapshot.header.run_id!==props.status?.run_id)return false;
 title.value=snapshot.header.metadata.title;await view.apply(snapshot);
 return !disposed&&view===terminal.value&&snapshot.header.run_id===props.status?.run_id;
}
function activate(){if(!props.active&&!props.blocked)emit('activate',props.pane.id,false);}
function focus(){terminal.value?.focus();}
function resize(cols:number,rows:number,w:number,h:number){const run=props.status?.run_id;if(run)emit('resize',props.pane.id,run,cols,rows,w,h);}
defineExpose({apply,focus,fit:()=>terminal.value?.fit(),selectAll:()=>terminal.value?.selectAll(),get ready(){return terminal.value?.ready??false;}});
onBeforeUnmount(()=>{disposed=true;});
</script>
<template>
 <section :id="`layout-${pane.id}`" class="pane-surface" :data-pane-id="pane.id" :data-active="active?'true':'false'" :aria-label="`${pane.content.kind==='app'?'アプリ':'端末'} ${pane.id.slice(0,8)}`" @pointerdown.capture="activate" @focusin.capture="activate">
  <div class="pane-heading"><button class="quiet" :aria-pressed="active" :aria-label="`${pane.content.kind==='app'?'アプリ':'端末'} ${pane.id.slice(0,8)} を選択`" :disabled="blocked" @click="emit('activate',pane.id,true)"><span>{{title||paneCaption(pane)}}</span><small>{{pane.id.slice(0,8)}}{{active?' · 入力先':''}}</small></button><span class="pane-state">{{pane.content.kind==='app'?'アプリ':status?.status==='running'?'稼働中':status?.status==='exited'?'終了':status?.status==='failed'?'エラー':status?'停止中':'取得中'}}</span></div>
  <div v-if="displayManager&&bands.length" class="display-bands"><DisplaySurface v-for="entry in bands" :key="entry.metadata.id" :entry="entry" :manager="displayManager" :operations="displayOperations??[]" :blocked="blocked" /></div>
  <div class="pane-content" :class="{'has-display-panels':panels.length>0}">
  <div class="pane-terminal">
  <TerminalPane v-if="pane.content.kind==='terminal'&&status?.run_id" ref="terminal" :key="status.run_id" :enabled="active&&status.status==='running'" :resizable="status.status==='running'" :blocked="blocked" @input="bytes=>emit('input',pane.id,bytes)" @resize="resize" @notice="code=>emit('notice',code)" @escape-u-i="emit('escapeUI')" />
  <div v-else-if="pane.content.kind==='app'" class="pane-empty">アプリの表示はまだ利用できません。</div>
  <div v-else class="pane-empty">{{status?'端末は停止しています。入力先に選び、起動してください。':'端末の状態を取得しています。'}}</div>
  </div>
  <aside v-if="displayManager&&panels.length" class="display-panels" aria-label="拡張のパネル" :style="{width:`${Math.max(...panels.map(entry=>entry.metadata.size))}px`}"><DisplaySurface v-for="entry in panels" :key="entry.metadata.id" :entry="entry" :manager="displayManager" :operations="displayOperations??[]" :blocked="blocked" /></aside>
  </div>
 </section>
</template>
