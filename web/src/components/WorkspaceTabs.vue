<script setup lang="ts">
import { onBeforeUpdate,onUpdated,ref,watch } from 'vue';
import type { Tab,UUID } from '../protocol';
const props=defineProps<{tabs:Tab[];active:UUID;disabled:boolean}>();
const emit=defineEmits<{select:[UUID]}>();
const list=ref<HTMLElement>(),roving=ref<UUID>(props.active);
let movedFocus:HTMLElement|null=null;
// Moving a keyed focused button can make the browser drop focus to body.
onBeforeUpdate(()=>{const active=document.activeElement;movedFocus=active instanceof HTMLElement&&list.value?.contains(active)?active:null;});
onUpdated(()=>{if(movedFocus?.isConnected&&document.activeElement===document.body)movedFocus.focus();movedFocus=null;});
watch(()=>[props.tabs,props.active] as const,()=>{if(!list.value?.contains(document.activeElement)||!props.tabs.some(t=>t.id===roving.value))roving.value=props.active;});
function keys(event:KeyboardEvent,index:number){
 if(event.isComposing||event.altKey||event.ctrlKey||event.metaKey||props.disabled)return;
 let next:number;
 switch(event.key){case 'ArrowRight':next=(index+1)%props.tabs.length;break;case 'ArrowLeft':next=(index+props.tabs.length-1)%props.tabs.length;break;case 'Home':next=0;break;case 'End':next=props.tabs.length-1;break;default:return;}
 event.preventDefault();event.stopPropagation();roving.value=props.tabs[next]!.id;
 const button=list.value?.querySelectorAll<HTMLButtonElement>('[role=tab]')[next];button?.focus();button?.scrollIntoView({block:'nearest',inline:'nearest'});
}
function count(tab:Tab){const apps=tab.panes.filter(p=>p.content.kind==='app').length;return `${tab.panes.length-apps}端末${apps?`・${apps}アプリ`:''}`;}
function leave(event:FocusEvent){if(!list.value?.contains(event.relatedTarget as Node|null))roving.value=props.active;}
</script>
<template>
 <div ref="list" class="workspace-tabs" role="tablist" aria-label="タブ" @focusout="leave">
  <button v-for="(tab,index) in tabs" :id="`tab-${tab.id}`" :key="tab.id" type="button" role="tab" :aria-selected="active===tab.id" :aria-controls="`panel-${tab.id}`" :tabindex="roving===tab.id?0:-1" :disabled="disabled" @focus="roving=tab.id" @keydown="keys($event,index)" @click="emit('select',tab.id)"><span>{{tab.label||`タブ ${index+1}`}}</span><small>{{count(tab)}}</small></button>
 </div>
 <div v-for="tab in tabs.filter(t=>t.id!==active)" :id="`panel-${tab.id}`" :key="tab.id" role="tabpanel" :aria-labelledby="`tab-${tab.id}`" hidden />
</template>
