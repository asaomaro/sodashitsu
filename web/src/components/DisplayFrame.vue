<script setup lang="ts">
import { computed, inject, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { displayFocusKey, type DisplayFocusLease } from '../display-focus';
import { FrameHost } from '../display-frame/host';
import type { DisplayAttachment, DisplayClient, DisplayView } from '../display-client';
const props=defineProps<{entry:DisplayView;manager:DisplayClient;blocked:boolean;head?:HTMLElement}>();
const emit=defineEmits<{escape:[];problem:[];closing:[HTMLElement]}>();
const focus=inject(displayFocusKey,null),engaged=ref(false),visible=ref(false);
const scripted=computed(()=>props.entry.metadata.format==='script-html');
let focusLease:DisplayFocusLease|null=null,visibility:IntersectionObserver|null=null;
const container=ref<HTMLElement>();let host:FrameHost|null=null,lease:DisplayAttachment|null=null,live=true;
onMounted(()=>{
 if(!container.value)return;
 host=new FrameHost(container.value,props.entry.metadata.format==='script-html'?'script':'static',{
  ready:()=>{if(live)lease?.ready();},
  action:value=>{if(live&&!props.blocked)try{lease?.action(value);}catch{emit('problem');}},
  escape:()=>{if(live&&!props.blocked){if(scripted.value)focusLease?.escape();else emit('escape');}},
  failed:reason=>{if(live)lease?.failed(reason);},
 });
 const currentHost=host;
 lease=props.manager.attach(props.entry.metadata,{
  render:(format,content)=>{const accepted=currentHost.render(format,content);focusLease?.check();return accepted;},
  data:raw=>currentHost.data(raw),close:()=>{if(document.activeElement===currentHost.element)emit('closing',currentHost.element);focusLease?.close();currentHost.close();},
 });
 if(scripted.value){
  if(!focus)lease?.failed('unsupported');
  else focusLease=focus.attach(props.entry.metadata.pane_id,currentHost.element,()=>props.head??null,()=>lease?.failed('focus_steal'),value=>{engaged.value=value;currentHost.element.tabIndex=value?0:-1;});
  focusLease?.setBlocked(props.blocked||!visible.value);
 }
 host.setVisible(false);
 visibility=new IntersectionObserver(entries=>{
  if(!live||host!==currentHost)return;
  const observed=entries.find(entry=>entry.target===container.value);if(!observed)return;
  visible.value=observed.isIntersecting&&observed.intersectionRect.width>0&&observed.intersectionRect.height>0;
  currentHost.setVisible(visible.value&&!props.blocked);focusLease?.setBlocked(props.blocked||!visible.value);
 });
 visibility.observe(container.value);
});
function engage(event:Event){focusLease?.engage(event);}
watch(()=>props.blocked,value=>{host?.setVisible(visible.value&&!value);focusLease?.setBlocked(value||!visible.value);});
onBeforeUnmount(()=>{live=false;visibility?.disconnect();visibility=null;focusLease?.close();focusLease=null;lease?.close();lease=null;host?.close();host=null;});
</script>
<template><div class="display-frame-shell">
 <div ref="container" class="display-frame" :inert="blocked||(scripted&&!engaged)||undefined" />
 <button v-if="scripted&&!engaged" class="display-engage" :disabled="blocked||!visible||entry.phase!=='ready'" @click="engage">操作を始める</button>
</div></template>
