<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import type { Target, Plan } from '../pane-transfer';
const props=defineProps<{ stage:string; message:string; targets:Target[]; selected:string; plan?:Plan; source:string }>();
const emit=defineEmits<{close:[];select:[string];prepare:[];back:[];apply:[];verify:[]}>();
const dialog=ref<HTMLDialogElement>(), title=ref<HTMLElement>(), back=ref<HTMLButtonElement>();
let focusRevision=0, stageRevision=0;
let preparingFocus: { owned:boolean; revision:number } | undefined;
const focusChanged=()=>{focusRevision++;};
watch(()=>props.stage,stage=>{
  const revision=++stageRevision;
  if(stage==='preparing'){
    preparingFocus={owned:ownsFocus(),revision:focusRevision};
  }else if(stage==='confirm'){
    const prior=preparingFocus, owner=dialog.value;
    preparingFocus=undefined;
    void nextTick(()=>{
      if(!prior?.owned || !owner || dialog.value!==owner || !owner.isConnected || !owner.open ||
         props.stage!=='confirm' || stageRevision!==revision || focusRevision!==prior.revision ||
         !(document.activeElement===document.body || owner.contains(document.activeElement)))return;
      back.value?.focus();
    });
  }else preparingFocus=undefined;
},{flush:'sync'});
function keyboard(e:KeyboardEvent){
  if(e.isComposing||e.keyCode===229){if(e.key==='Escape'||e.key==='Enter')e.preventDefault();return;}
  if(e.key!=='Tab')return;
  const stops=Array.from(dialog.value?.querySelectorAll<HTMLElement>('button:not(:disabled),select:not(:disabled)')??[]), i=stops.indexOf(document.activeElement as HTMLElement);
  if(e.shiftKey&&i<=0||!e.shiftKey&&(i<0||i===stops.length-1)){e.preventDefault();(e.shiftKey?stops.at(-1):stops[0])?.focus();}
}
function ownsFocus(){return !!dialog.value?.contains(document.activeElement);}
defineExpose({ownsFocus});
onMounted(async()=>{document.addEventListener('focusin',focusChanged);await nextTick();dialog.value?.showModal();title.value?.focus();});
onBeforeUnmount(()=>{stageRevision++;document.removeEventListener('focusin',focusChanged);dialog.value?.close();});
</script>
<template>
<dialog ref="dialog" class="transfer-dialog" aria-labelledby="transfer-title" @cancel.prevent="emit('close')" @keydown="keyboard" @keydown.stop @keyup.stop @paste.stop @wheel.stop @pointerdown.stop>
 <h2 id="transfer-title" ref="title" tabindex="-1">別のタブへ移す</h2>
 <p>移動元: {{source}}</p><p role="status" data-transfer-stage>{{message}}</p>
 <template v-if="stage==='choose'">
  <p>現在のタブは移動先に選べません。</p>
  <label for="transfer-target">移動先</label><select id="transfer-target" :value="selected" @change="emit('select',($event.target as HTMLSelectElement).value)">
   <option value="">選んでください</option>
   <optgroup v-for="(w,wi) in targets" :key="w.workspace_id" :label="`${w.label || 'ワークスペース'} · ${w.workspace_id}`">
    <option v-for="(c,ci) in w.choices" :key="ci" :value="`${wi}:${ci}`" :disabled="!!c.disabled">{{c.destination.kind==='new_tab'?'新しいタブ':`${c.tab_label || 'タブ'} · ${c.destination.tab_id}`}}{{c.disabled?` （${c.disabled}）`:''}}</option>
   </optgroup>
  </select><button type="button" :disabled="!selected" @click="emit('prepare')">確認へ</button>
 </template>
 <template v-if="['confirm','sending','restoring'].includes(stage) && plan">
  <p>移動先: {{plan.destination.workspace_id}} / {{plan.destination.kind==='existing'?plan.destination.tab_id:'新しいタブ'}}</p>
  <p>{{plan.closes_tab?'元のタブを閉じます。':'元のタブは残ります。'}} {{plan.closes_workspace?'元のワークスペースも閉じます。':''}}</p>
  <button ref="back" type="button" :aria-disabled="stage!=='confirm'" @click="stage==='confirm' && emit('back')">戻る</button><button type="button" :aria-disabled="stage!=='confirm'" @click="stage==='confirm' && emit('apply')">移す</button>
 </template>
 <button v-if="stage==='unknown'" type="button" @click="emit('verify')">結果を確認</button>
 <button type="button" @click="emit('close')">{{stage==='sending'||stage==='restoring'||stage==='unknown'||stage==='done'?'閉じる':'取り消し'}}</button>
</dialog>
</template>
<style scoped>.transfer-dialog{width:min(620px,calc(100vw - 24px));max-height:calc(100dvh - 24px);overflow:auto;overflow-wrap:anywhere}.transfer-dialog select{display:block;max-width:100%;margin:.5rem 0}.transfer-dialog button{margin:.5rem .5rem 0 0}</style>
