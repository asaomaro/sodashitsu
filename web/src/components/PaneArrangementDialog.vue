<script setup lang="ts">
import {computed,nextTick,onBeforeUnmount,onMounted,ref,watch} from 'vue';
import type {Peer,Plan} from '../pane-arrangement';
const props=defineProps<{stage:string;message:string;source?:Peer;peers:Peer[];selected:string;kind:string;edge:string;verifying:boolean;plan?:Plan}>();
const emit=defineEmits<{close:[];select:[string];kind:[string];edge:[string];prepare:[];back:[];apply:[];verify:[]}>();
const dialog=ref<HTMLDialogElement>(),title=ref<HTMLElement>(),back=ref<HTMLButtonElement>(),choice=ref<HTMLSelectElement>();
let focusRevision=0,stageRevision=0;let prior:{owned:boolean;revision:number}|undefined;
const focusChanged=()=>{focusRevision++;};
function ownsFocus(){return !!dialog.value?.contains(document.activeElement);}
watch(()=>props.stage,(stage,old)=>{
 const revision=++stageRevision;
 if(stage==='preparing'){prior={owned:ownsFocus(),revision:focusRevision};return;}
 const previous=stage==='confirm'?prior:stage==='choose'&&old==='confirm'?{owned:ownsFocus(),revision:focusRevision}:undefined;prior=undefined;
 if(!previous)return;const owner=dialog.value;
 void nextTick(()=>{if(previous.owned&&owner&&dialog.value===owner&&owner.isConnected&&owner.open&&stageRevision===revision&&props.stage===stage&&focusRevision===previous.revision&&(document.activeElement===document.body||owner.contains(document.activeElement)))(stage==='confirm'?back.value:choice.value)?.focus();});
},{flush:'sync'});
function keyboard(e:KeyboardEvent){if(e.isComposing||e.keyCode===229){if(e.key==='Escape'||e.key==='Enter')e.preventDefault();return;}if(e.key!=='Tab')return;const stops=Array.from(dialog.value?.querySelectorAll<HTMLElement>('button:not(:disabled),select:not(:disabled)')??[]),i=stops.indexOf(document.activeElement as HTMLElement);if(e.shiftKey&&i<=0||!e.shiftKey&&(i<0||i===stops.length-1)){e.preventDefault();(e.shiftKey?stops.at(-1):stops[0])?.focus();}}
function closeNative(){dialog.value?.close();}
defineExpose({ownsFocus,closeNative});
onMounted(async()=>{document.addEventListener('focusin',focusChanged);await nextTick();dialog.value?.showModal();title.value?.focus();});
onBeforeUnmount(()=>{stageRevision++;document.removeEventListener('focusin',focusChanged);dialog.value?.close();});
const confirmedPeer=computed(()=>{const id=props.plan?.intent.peer_id;return props.peers.find(p=>p.pane_id===id);});
const label=(p:Peer)=>`${p.label||'端末'} · ${p.pane_id} · ${p.running?'稼働中':'停止'}${p.visible?'':' · 非表示'}`;
</script>
<template>
<dialog ref="dialog" class="arrangement-dialog" aria-labelledby="arrangement-title" @cancel.prevent="emit('close')" @keydown="keyboard" @keydown.stop @keyup.stop @paste.stop @wheel.stop @pointerdown.stop>
 <h2 id="arrangement-title" ref="title" tabindex="-1">端末の配置を変える</h2><p v-if="source">残す端末: {{label(source)}}</p><p role="status" data-arrangement-stage>{{message}}</p>
 <template v-if="stage==='choose'"><p v-if="!peers.length">同じタブに相手の端末がありません。</p><label>操作 <select ref="choice" :value="kind" @change="emit('kind',($event.target as HTMLSelectElement).value)"><option value="swap">位置を交換</option><option value="move_edge">相手の辺へ移動</option><option value="replace">相手を閉じて場所を引き継ぐ</option></select></label>
 <label>相手 <select :value="selected" @change="emit('select',($event.target as HTMLSelectElement).value)"><option value="">選んでください</option><option v-for="p in peers" :key="p.pane_id" :value="p.pane_id">{{label(p)}}</option></select></label>
 <label v-if="kind==='move_edge'">辺 <select :value="edge" @change="emit('edge',($event.target as HTMLSelectElement).value)"><option value="left">左</option><option value="right">右</option><option value="up">上</option><option value="down">下</option></select></label><button type="button" :disabled="!selected" @click="emit('prepare')">確認へ</button></template>
 <template v-if="['confirm','sending','restoring'].includes(stage)&&plan"><p>相手: {{confirmedPeer ? label(confirmedPeer) : plan.intent.peer_id}}</p><p v-if="plan.intent.kind==='replace'">相手の端末を終了して閉じます。拡大表示は解除されます。</p><p v-else-if="plan.intent.kind==='move_edge'">相手の {{plan.intent.edge}} の辺へ移動します。</p><p v-else>端末の位置を交換します。</p><button ref="back" type="button" :aria-disabled="stage!=='confirm'" @click="stage==='confirm'&&emit('back')">戻る</button><button type="button" :aria-disabled="stage!=='confirm'" @click="stage==='confirm'&&emit('apply')">{{plan.intent.kind==='replace'?'相手を閉じて引き継ぐ':'配置を変える'}}</button></template>
 <button v-if="stage==='unknown'||stage==='checking'||stage==='restoring'&&verifying" type="button" :aria-disabled="stage!=='unknown'" @click="stage==='unknown'&&emit('verify')">結果を確認</button><button type="button" @click="emit('close')">{{['sending','restoring','unknown','done'].includes(stage)?'閉じる':'取り消し'}}</button>
</dialog>
</template>
<style scoped>.arrangement-dialog{width:min(620px,calc(100vw - 24px));max-height:calc(100dvh - 24px);overflow:auto;overflow-wrap:anywhere}.arrangement-dialog label{display:block;margin:.5rem 0}.arrangement-dialog select{max-width:100%}.arrangement-dialog button{margin:.5rem .5rem 0 0}</style>
