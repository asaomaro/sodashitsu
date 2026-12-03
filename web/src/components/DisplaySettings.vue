<script setup lang="ts">
import { computed,nextTick,onBeforeUnmount,ref,shallowRef,watch } from 'vue';
import type { Client,Phase } from '../client';
import type { DisplayOperations,DisplayOperationView } from '../display-operations';
import { displayPreferences,type DisplayPreferences } from '../displays';
import { readTerminalFileLocality, writeTerminalFileLocality, terminalFileLocalityChanged } from '../terminal-file-preferences';
import type { Locality } from '../terminal-file-api';
import type { LayoutPreferenceStore, Dock, Edge } from '../display-layout-preferences';
import DisplayOperationStatus from './DisplayOperationStatus.vue';
const props=defineProps<{client:Pick<Client,'displayPreferences'|'displayGeneration'>;phase:Phase;open:boolean;owner:DisplayOperations;operations:readonly DisplayOperationView[];layoutPreferences:LayoutPreferenceStore;layoutRevision:number}>();
const emit=defineEmits<{close:[]}>();
const dialog=ref<HTMLDialogElement>(),heading=ref<HTMLElement>(),cancelButton=ref<HTMLButtonElement>(),askButton=ref<HTMLButtonElement>();
const source=shallowRef<DisplayPreferences|null>(null),draft=ref(false),loading=ref(false),message=ref('');
const confirmation=shallowRef<{version:string;enabled:boolean;epoch:number}|null>(null);
const locality=ref<Locality>(readTerminalFileLocality());
function localityChanged(){locality.value=readTerminalFileLocality();}
window.addEventListener(terminalFileLocalityChanged,localityChanged);
window.addEventListener('storage',localityChanged);
function setLocality(event:Event){writeTerminalFileLocality((event.target as HTMLSelectElement).value as Locality);localityChanged();}
const ready=computed(()=>props.phase==='ready');
const layoutValue=computed(()=>{void props.layoutRevision;return props.layoutPreferences.value;});
const layoutUnsaved=computed(()=>{void props.layoutRevision;return props.layoutPreferences.unsaved;});
let generation=0,sourceEpoch=-1,disposed=false,cancelRead:(()=>void)|null=null,opener:HTMLElement|null=null;
function usable(element:HTMLElement|null):element is HTMLElement{return !!element?.isConnected&&!!element.getClientRects().length&&!element.matches(':disabled');}
function stopRead(){generation++;cancelRead?.();cancelRead=null;loading.value=false;}
function invalidate(){stopRead();source.value=null;confirmation.value=null;draft.value=false;}
function current(g:number,epoch:number){return !disposed&&props.open&&ready.value&&generation===g&&props.client.displayGeneration===epoch;}
async function read(){
 if(!props.open||!ready.value||loading.value)return;
 invalidate();message.value='';const g=generation,epoch=props.client.displayGeneration;
 let cancel!:()=>void;const cancelled=new Promise<void>(resolve=>{cancel=resolve;});cancelRead=cancel;loading.value=true;
 try{const value=displayPreferences(await props.client.displayPreferences(cancelled));if(current(g,epoch)){source.value=value;sourceEpoch=epoch;draft.value=value.script_html_enabled;}}
 catch{if(current(g,epoch))message.value='現在の表示設定を確認できませんでした。変更は行っていません。';}
 finally{cancel();if(cancelRead===cancel)cancelRead=null;if(generation===g){loading.value=false;if(props.open&&props.client.displayGeneration!==epoch)message.value='接続が変わりました。現在の設定を読み直してください。';}}
}
async function ask(){
 if(!ready.value||loading.value||!source.value||draft.value===source.value.script_html_enabled)return;
 if(sourceEpoch!==props.client.displayGeneration){invalidate();void focusRemoved(generation);message.value='接続が変わりました。現在の設定を読み直してください。';return;}
 confirmation.value={version:source.value.version,enabled:draft.value,epoch:sourceEpoch};const g=generation;
 await nextTick();if(current(g,sourceEpoch)&&confirmation.value)cancelButton.value?.focus();
}
async function back(){confirmation.value=null;const g=generation;await nextTick();if(!disposed&&props.open&&generation===g)askButton.value?.focus();}
async function focusRemoved(g:number){await nextTick();if(!disposed&&props.open&&generation===g&&dialog.value?.open&&!dialog.value.contains(document.activeElement))heading.value?.focus();}
function submit(){
 const intent=confirmation.value;
 if(!intent||!props.open||!ready.value||loading.value)return;
 if(intent.epoch!==props.client.displayGeneration||source.value?.version!==intent.version||draft.value!==intent.enabled){invalidate();void focusRemoved(generation);message.value='接続または確認内容が変わりました。現在の設定を読み直してください。';return;}
 try{
  props.owner.submit(crypto.randomUUID(),{kind:'settings',version:intent.version,script_html_enabled:intent.enabled});
  invalidate();void focusRemoved(generation);message.value='保存を要求しました。下の操作IDで結果を確認できます。変更は自動再送しません。';
 }catch{message.value='保存要求を受け付けられませんでした。表示操作の結果を確認してください。';}
}
function close(){invalidate();message.value='';emit('close');}
function closed(event:Event){if(event.target===dialog.value&&!dialog.value?.open&&props.open)close();}
function keyboard(event:KeyboardEvent){
 event.stopPropagation();if(event.key!=='Tab'||!dialog.value?.open)return;
 const stops=[...dialog.value.querySelectorAll<HTMLElement>('button,input,select,[tabindex]')].filter(element=>element.tabIndex>=0&&usable(element));
 const index=stops.indexOf(document.activeElement as HTMLElement);
 if(!stops.length){event.preventDefault();heading.value?.focus();}
 else if(event.shiftKey&&index<=0){event.preventDefault();stops.at(-1)!.focus();}
 else if(!event.shiftKey&&(index<0||index===stops.length-1)){event.preventDefault();stops[0]!.focus();}
}
watch(()=>[props.open,props.phase] as const,async([open,phase],previous)=>{
 const wasOpen=previous?.[0]??false;invalidate();const g=generation;
 if(!open){dialog.value?.close();if(wasOpen&&phase!=='auth_required'&&document.activeElement===document.body&&usable(opener))opener.focus();return;}
 if(!wasOpen){opener=document.activeElement as HTMLElement;message.value='';}
 else message.value='接続が変わりました。現在の設定を読み直してから変更してください。';
 await nextTick();if(disposed||!props.open||g!==generation)return;
 if(!dialog.value?.open){dialog.value?.showModal();heading.value?.focus();}else if(!dialog.value.contains(document.activeElement))heading.value?.focus();
 if(!wasOpen&&ready.value)void read();
},{flush:'post',immediate:true});
onBeforeUnmount(()=>{window.removeEventListener(terminalFileLocalityChanged,localityChanged);window.removeEventListener('storage',localityChanged);disposed=true;invalidate();dialog.value?.close();});
</script>
<template>
 <dialog ref="dialog" class="display-settings" aria-labelledby="display-settings-title" @cancel.prevent="close" @close="closed" @keydown="keyboard" @paste.stop @wheel.stop>
  <div class="extension-header"><h2 id="display-settings-title" ref="heading" tabindex="-1">表示設定</h2><button type="button" class="quiet" @click="close">閉じる</button></div>
  <label>端末のファイルを開く場所 <select :value="locality" @change="setLocality"><option value="auto">自動判定</option><option value="local">同じマシン</option><option value="remote">別のマシン</option></select></label>
  <h3>このブラウザーの配置</h3>
  <label>パネルの既定 <select :value="(layoutValue.defaults.dock??'right')" @change="layoutPreferences.defaults(($event.target as HTMLSelectElement).value as Dock,layoutPreferences.value.defaults.edge??'top')"><option v-for="side in ['left','right','top','bottom','float']" :key="side" :value="side">{{side}}</option></select></label>
  <label>帯の既定 <select :value="(layoutValue.defaults.edge??'top')" @change="layoutPreferences.defaults(layoutPreferences.value.defaults.dock??'right',($event.target as HTMLSelectElement).value as Edge)"><option value="top">上</option><option value="bottom">下</option></select></label>
  <button type="button" @click="layoutPreferences.reset()">保存した配置を消去</button><p v-if="layoutUnsaved" role="status">保存できませんでした。この画面だけに適用しています。</p>
  <p v-if="!ready" role="status">接続の復旧を待っています。変更は再送しません。</p>
  <p v-if="message" role="status">{{message}}</p>
  <p v-if="loading" role="status">現在の設定を取得中…</p>
  <template v-if="source">
   <label class="display-checkbox"><input v-model="draft" type="checkbox" :disabled="!ready||loading||!!confirmation">スクリプト表示を許可する</label>
   <p>許可された拡張機能のスクリプトだけが対象です。拡張機能ごとの許可も必要です。</p>
   <template v-if="confirmation">
    <h3>{{confirmation.enabled?'スクリプト表示を許可しますか？':'スクリプト表示を禁止しますか？'}}</h3>
    <p v-if="confirmation.enabled">拡張機能のプログラムが表示面の中で動きます。信頼する拡張機能だけに許可してください。WebRTCを含む通信の完全な遮断は保証しません。</p><p v-else>開いているスクリプト表示を閉じます。再び許可しても、拡張機能が表示を作り直すまで戻りません。</p>
    <div class="dialog-actions"><button ref="cancelButton" type="button" class="quiet" @click="back">取り消し</button><button type="button" :disabled="!ready||loading" @click="submit">確認した設定を保存</button></div>
   </template>
   <button v-else ref="askButton" type="button" :disabled="!ready||loading||draft===source.script_html_enabled" @click="ask">確認へ進む</button>
  </template>
  <button type="button" class="quiet" :disabled="!ready||loading" @click="read">現在の設定を読み直す</button>
  <h3 v-if="operations.length">表示操作の結果</h3>
  <DisplayOperationStatus v-for="operation in operations" :key="operation.id" :operation="operation" :owner="owner" :disabled="!ready" />
 </dialog>
</template>
