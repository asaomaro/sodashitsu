<script setup lang="ts">
import { computed, inject, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { displayFocusKey, type DisplayFocusLease } from '../display-focus';
import { FrameHost } from '../display-frame/host';
import type {PrefixChord,RelayKey} from '../display-frame/protocol';
import type { DisplayAttachment, DisplayClient, DisplayView } from '../display-client';
const props=defineProps<{entry:DisplayView;manager:DisplayClient;blocked:boolean;head?:HTMLElement;externalControls?:boolean;direct?:{prefix:PrefixChord;current:()=>boolean;start:()=>boolean;key:(input:RelayKey)=>boolean;activity:()=>boolean}}>();
const emit=defineEmits<{escape:[];problem:[];closing:[HTMLElement];engaged:[boolean]}>();
const focus=inject(displayFocusKey,null),engaged=ref(false),visible=ref(false);
const scripted=computed(()=>props.entry.metadata.format==='script-html');
let focusLease:DisplayFocusLease|null=null,visibility:IntersectionObserver|null=null;
const container=ref<HTMLElement>();let host:FrameHost|null=null,lease:DisplayAttachment|null=null,live=true;
let directRendered=false,directAttempted=false;
let staticFocused=false,focusTimer:ReturnType<typeof setTimeout>|null=null,closingNotified=false;
function notifyClosing(element:HTMLIFrameElement) {
 if(!closingNotified && document.activeElement===element){closingNotified=true;emit('closing',element);}
}
function currentDirect(){return !!props.direct?.current() && live && !props.blocked && visible.value && !!host && document.visibilityState==='visible';}
function relayAllowed(){return currentDirect()&&document.hasFocus()&&document.activeElement===host?.element&&engaged.value;}
function tryDirect(){if(!directAttempted&&directRendered&&currentDirect()){directAttempted=true;focusLease?.activateDirect();}}
function inspectStaticFocus(){
 focusTimer=null;
 if(!live||scripted.value||!host)return;
 const focused=document.activeElement===host.element;
 if(focused===staticFocused)return;
 staticFocused=focused;emit('engaged',focused);
}
function scheduleStaticFocus(){
 if(!live||scripted.value||focusTimer!==null)return;
 focusTimer=setTimeout(inspectStaticFocus,0);
}
onMounted(()=>{
 if(!container.value)return;
 host=new FrameHost(container.value,props.entry.metadata.format==='script-html'?'script':'static',{
  ready:()=>{if(live)lease?.ready();},
  action:value=>{if(live&&!props.blocked)try{lease?.action(value);}catch{emit('problem');}},
  escape:()=>{if(live&&!props.blocked){if(scripted.value)focusLease?.escape();else emit('escape');}},
  prefixStart:()=>relayAllowed()?props.direct?.start()??false:false,
  prefixKey:input=>relayAllowed()?props.direct?.key(input)??false:false,
  directActivity:()=>{if(currentDirect()&&props.direct?.activity())focusLease?.directActivity();},
  failed:reason=>{if(live)lease?.failed(reason);},
 });
 const currentHost=host;
 currentHost.element.setAttribute('data-display-frame','');
 if(scripted.value)currentHost.element.setAttribute('data-display-script','');
 lease=props.manager.attach(props.entry.metadata,{
  render:(format,content)=>{const accepted=currentHost.render(format,content,props.direct?.prefix);directRendered=accepted&&!!props.direct;tryDirect();focusLease?.check();return accepted;},
  data:raw=>currentHost.data(raw),close:()=>{notifyClosing(currentHost.element);focusLease?.close();currentHost.close();},
 });
 if(scripted.value){
  if(!focus)lease?.failed('unsupported');
  else focusLease=focus.attach(props.entry.metadata.pane_id,currentHost.element,()=>props.head??null,()=>lease?.failed('focus_steal'),value=>{engaged.value=value;emit('engaged',value);currentHost.element.tabIndex=value?0:-1;},props.direct ? ()=>props.direct?.current()??false : undefined);
  focusLease?.setBlocked(props.blocked||!visible.value);
 }
 if(!scripted.value){document.addEventListener('focusin',scheduleStaticFocus,true);window.addEventListener('blur',scheduleStaticFocus);}
 host.setVisible(false);
 visibility=new IntersectionObserver(entries=>{
  if(!live||host!==currentHost)return;
  const observed=entries.find(entry=>entry.target===container.value);if(!observed)return;
  visible.value=observed.isIntersecting&&observed.intersectionRect.width>0&&observed.intersectionRect.height>0;
  currentHost.setVisible(visible.value&&!props.blocked);focusLease?.setBlocked(props.blocked||!visible.value);tryDirect();
 });
 visibility.observe(container.value);
});
function engage(event:Event){focusLease?.engage(event);}
function end(){focusLease?.escape();}
function focusInside(){if(!scripted.value&&!props.blocked&&visible.value)host?.element.focus({preventScroll:true});}
defineExpose({engage,end,focusInside});
watch(()=>props.direct ? JSON.stringify(props.direct.prefix) : null,key=>{const prefix=props.direct?.prefix;if(key&&prefix&&directRendered)host?.updatePrefix(prefix);});
watch(()=>props.blocked,value=>{host?.setVisible(visible.value&&!value);focusLease?.setBlocked(value||!visible.value);});
onBeforeUnmount(()=>{
 if(host)notifyClosing(host.element);
 live=false;if(focusTimer!==null)clearTimeout(focusTimer);focusTimer=null;
 document.removeEventListener('focusin',scheduleStaticFocus,true);window.removeEventListener('blur',scheduleStaticFocus);
 visibility?.disconnect();visibility=null;focusLease?.close();focusLease=null;
 if(staticFocused){staticFocused=false;emit('engaged',false);}
 lease?.close();lease=null;host?.close();host=null;
});
</script>
<template><div class="display-frame-shell">
 <div ref="container" class="display-frame" :data-display-engaged="scripted ? (engaged ? '1' : '0') : undefined" :inert="blocked||(scripted&&!engaged&&!direct)||undefined" />
 <button v-if="!externalControls&&scripted&&!engaged" class="display-engage" :disabled="blocked||!visible||entry.phase!=='ready'" @click="engage">操作を始める</button>

</div></template>

<style scoped>
.display-frame-shell { position:relative; width:100%;height:100%;min-width:0;min-height:0; }
.display-frame { width:100%;height:100%; }
.display-frame :deep(iframe) { display:block;width:100%;height:100%;border:0;background:var(--soda-bg,#1e1f29); }
.display-engage { position:absolute;inset:0;margin:auto;width:max-content;height:max-content; }
</style>
