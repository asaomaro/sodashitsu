<script setup lang="ts">
import { nextTick,onBeforeUnmount,ref } from 'vue';
import type { Pane,PaneStatus,Snapshot,UUID } from '../protocol';
import TerminalPane from './TerminalPane.vue';
const props=defineProps<{pane:Pane;status:PaneStatus|null;active:boolean;blocked:boolean}>();
const emit=defineEmits<{activate:[UUID,boolean];input:[UUID,Uint8Array];resize:[UUID,UUID,number,number,number,number];notice:[string];escapeUI:[]}>();
const terminal=ref<InstanceType<typeof TerminalPane>>(),title=ref('');let disposed=false;
async function apply(snapshot:Snapshot):Promise<boolean>{
 await nextTick();const view=terminal.value;
 if(disposed||!view||snapshot.header.pane_id!==props.pane.id||snapshot.header.run_id!==props.status?.run_id)return false;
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
 <section :id="`layout-${pane.id}`" class="pane-surface" :data-pane-id="pane.id" :data-active="active?'true':'false'" :aria-label="`端末 ${pane.id.slice(0,8)}`" @pointerdown.capture="activate" @focusin.capture="activate">
  <div class="pane-heading"><button class="quiet" :aria-pressed="active" :aria-label="`端末 ${pane.id.slice(0,8)} を選択`" :disabled="blocked" @click="emit('activate',pane.id,true)"><span>{{title||pane.label||pane.shell}}</span><small>{{pane.id.slice(0,8)}}{{active?' · 入力先':''}}</small></button><span class="pane-state">{{status?.status==='running'?'稼働中':status?.status==='exited'?'終了':status?.status==='failed'?'エラー':status?'停止中':'取得中'}}</span></div>
  <TerminalPane v-if="status?.run_id" ref="terminal" :key="status.run_id" :enabled="active&&status.status==='running'" :resizable="status.status==='running'" :blocked="blocked" @input="bytes=>emit('input',pane.id,bytes)" @resize="resize" @notice="code=>emit('notice',code)" @escape-u-i="emit('escapeUI')" />
  <div v-else class="pane-empty">{{status?'端末は停止しています。入力先に選び、起動してください。':'端末の状態を取得しています。'}}</div>
 </section>
</template>
