<script setup lang="ts">
import {computed,inject,onBeforeUnmount,onMounted,ref,shallowRef,watch} from 'vue';
import {NativePreviewKey,NativeCompositionKey} from '../injection.js';
import {useSessionStore} from '../store/session.js';
import {useMachinesStore} from '../store/machines.js';
import type {NativePreviewCapture} from '../../../../../candidate/native-preview-port';
import WebPreview from './WebPreview.vue';
import PreviewOwnerBridge from './PreviewOwnerBridge.vue';
const props=defineProps<{workspaceId:string;tabId:string;fallbackPaneId:string;active:boolean}>();
const port=inject(NativePreviewKey,null),native=inject(NativeCompositionKey,null),session=useSessionStore(),machines=useMachinesStore();
const capturedMachine=machines.selectedId,source=ref(''),capture=shallowRef<NativePreviewCapture>(),problem=ref('');
const foreground=ref(!document.hidden),pageLive=ref(true);const visibility=()=>{foreground.value=!document.hidden;};
const onPageHide=()=>{pageLive.value=false;retire();};const onPageShow=()=>{pageLive.value=true;if(visible.value&&!capture.value)void open();};
onMounted(()=>{document.addEventListener('visibilitychange',visibility);window.addEventListener('pagehide',onPageHide);window.addEventListener('pageshow',onPageShow);});
let sequence=0,dead=false;
const panes=computed(()=>{void native?.workspaceRevision.value;const doc=native?.client.state;
 return [...session.panes.values()].filter(p=>!p.virtual&&session.tabs.get(p.tabId)?.workspaceId===props.workspaceId&&
   doc?.snapshot.workspaces.some(w=>w.id===props.workspaceId&&w.tabs.some(t=>t.panes.some(q=>q.id===p.id&&q.content.kind==='terminal'))));});
const chosen=computed(()=>panes.value.find(p=>p.id===source.value)?.id||panes.value[0]?.id||'');
const visible=computed(()=>props.active&&foreground.value&&pageLive.value);
function retire(){sequence++;capture.value?.release();capture.value=undefined;}
watch([chosen,()=>machines.selectedId],()=>{retire();problem.value='';if(visible.value)void open();},{flush:'sync'});
watch(()=>port?.stamp.value,()=>{if(capture.value?.current())return;retire();problem.value='';if(visible.value)void open();},{flush:'sync'});
watch(visible,value=>{if(value&&!capture.value)void open();},{immediate:true});
async function open(){
 if(!port||!chosen.value||!visible.value||dead||machines.selectedId!==capturedMachine)return;
 const serial=++sequence,pane=chosen.value,workspace=props.workspaceId;
 const current=()=>!dead&&serial===sequence&&machines.selectedId===capturedMachine&&chosen.value===pane;
 try{const result=await port.capture(workspace,pane,current);if(current())capture.value=result;else result.release();}
 catch {if(current())problem.value='表示元のペインと接続を確認できません。';}
}
onBeforeUnmount(()=>{dead=true;retire();document.removeEventListener('visibilitychange',visibility);window.removeEventListener('pagehide',onPageHide);window.removeEventListener('pageshow',onPageShow);});
</script>
<template>
 <PreviewOwnerBridge v-if="capture" :client="capture.client" :connection="capture.connection" :target="capture.target" :capture-controller="capture.captureController" :current="capture.current" :machine="capturedMachine === 'local' ? undefined : capturedMachine" :visible="visible" v-slot="{owner}">
  <WebPreview v-model:source-pane="source" :panes="panes" :owner="owner" :visible="visible" :problem="problem" />
 </PreviewOwnerBridge>
 <WebPreview v-else v-model:source-pane="source" :panes="panes" :visible="visible" :problem="problem" />
</template>
