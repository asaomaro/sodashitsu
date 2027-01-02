<script setup lang="ts">
import { computed,inject,onBeforeUnmount,onMounted,watch,ref } from 'vue';
import type { NativeDisplayInfo } from '../display/faceInfo.js';
import { ConnectionKey,DisplayControllerKey,DisplayHostKey,NativeCompositionKey } from '../injection.js';
import { useDisplayStore } from '../store/display.js';
import { useViewStore } from '../store/view.js';
import { headFocusTarget } from '../display/displayOps.js';
import { registerFrame,unregisterFrame } from '../display/frameRegistry.js';
import NativeFrame from '../../../../../src/components/DisplayFrame.vue';
import { PrefixRelay } from '../display/prefixRelay.js';
import { beginRelayNavigation, parkFocusAfterRelay } from '../display/relayFocus.js';
import { chordToKeyInput } from '@sodashitsu/client-core';
import { openAgentPicker, openRightPanel, pjGitSubView, requestAppOpenTerminal, requestPjOpenFile, setAppTerminalBar, setPjViewMode } from '../store/pjPanel.js';
import type { AgentModelsCatalog, NavigateRequest, TerminalBarItem, TerminalOpenMode } from '../../../../../src/display-frame/protocol';
const props=defineProps<{info:NativeDisplayInfo;content?:unknown;main?:boolean;directCheck?:()=>boolean}>();
const composition=inject(NativeCompositionKey,null),conn=inject(ConnectionKey,null);
const controller=inject(DisplayControllerKey,null),host=inject(DisplayHostKey,undefined),store=useDisplayStore(),view=useViewStore();
const entry=computed(()=>{void store.infos;return controller?.view(props.info.id) ?? null;});
const frame=ref<InstanceType<typeof NativeFrame>|null>(null),head=ref<HTMLElement>();
const registration={focusInside:()=>frame.value?.focusInside(),engageFromButton:(event:Pick<MouseEvent,'detail'>)=>frame.value?.engage(event as MouseEvent),endEngage:()=>{frame.value?.end();host?.focusTerminal(props.info.paneId);}};
const blocked=computed(()=>view.modalOpen || document.hidden || (!!props.main && (view.keysCaptured || view.graphVisible)));
const keymap=computed(()=>host?.relayKeymap?.());
let relay:PrefixRelay|null=null;
watch(keymap,()=>{relay?.dispose();relay=null;});
const direct=computed(()=>{
 const map=keymap.value;if(!props.main||!props.directCheck||!props.directCheck()||props.info.format!=='script-html'||props.info.metadata.owner.scope==='pane'||!map||!host?.runRelayedAction)return undefined;
 const prefix=chordToKeyInput(map.prefix);
 const version=props.info.version,id=props.info.id,instance=entry.value?.instance;
 const current=()=>!!instance&&keymap.value===map&&!!props.directCheck?.()&&!blocked.value&&props.info.id===id&&props.info.version===version&&entry.value?.instance===instance&&entry.value.metadata.id===id&&entry.value.metadata.version===version;
 const ensure=()=>relay??=new PrefixRelay({keymap:()=>map,run:action=>{if(!current())return;beginRelayNavigation();host.runRelayedAction!(action);parkFocusAfterRelay();}});
 return {prefix:{key:prefix.key,ctrl:prefix.ctrl,alt:prefix.alt,shift:prefix.shift,meta:prefix.meta},current,activity:()=>current()&&ensure().activity(),start:()=>current()?ensure().start():false,key:(input:import('../../../../../src/display-frame/protocol').RelayKey)=>current()?ensure().key(input):false};
});
const terminal=computed(()=>{
 const metadata=entry.value?.metadata;
 if(!composition||!metadata||metadata.format!=='script-html'||metadata.owner.scope==='pane')return undefined;
 return (pane:string,current:()=>boolean,focused:(textarea:HTMLTextAreaElement)=>boolean,register:(textarea:HTMLTextAreaElement,valid:()=>boolean)=>()=>void,failed:()=>void)=>
   composition.embeddedTerminalPort(metadata,pane,current,focused,register,failed);
});
function sync(){if(props.main)controller?.manager.releaseOrdinary(props.info.metadata);else controller?.ordinary(props.info.metadata,false,true);}
onMounted(()=>{head.value=headFocusTarget(props.info.id) ?? undefined;sync();registerFrame(props.info.id,registration);});
watch(()=>props.info.version,sync);
onBeforeUnmount(()=>{relay?.dispose();relay=null;unregisterFrame(props.info.id,registration);setAppTerminalBar(props.info.paneId,null);props.main ? controller?.manager.visibility(props.info.metadata,false) : controller?.ordinary(props.info.metadata,false,false);});
function onOpenTerminal(paneId:string|null,mode:TerminalOpenMode){requestAppOpenTerminal(props.info.paneId,paneId,mode);}
function onTerminalBar(items:TerminalBarItem[]|null){setAppTerminalBar(props.info.paneId,items);}
function onNavigate(req:NavigateRequest){
 if(req.target==='files'){setPjViewMode('files');if(req.path)requestPjOpenFile(req.path);return;}
 if(req.target==='git'){pjGitSubView.value=req.sub_view==='graph'?'git-graph':'git-diff';setPjViewMode('git');return;}
 if(req.target==='board'){openRightPanel('board');return;}
 if(req.target==='tasks'){view.setScreen('schedule');return;}
}
function pickAgent(req:{title?:string;kind?:string;model?:string;effort?:string;allow_unset?:boolean}){
 return openAgentPicker({title:req.title,kind:req.kind,model:req.model,effort:req.effort,allowUnset:req.allow_unset});
}
async function fetchAgentModels(req:{kind:string;refresh?:boolean}):Promise<AgentModelsCatalog>{
 if(!conn)return {kind:req.kind,models:[],message:'unavailable'};
 try{
  const cat=await conn.request('agent.model_options',{kind:req.kind as Parameters<typeof conn.request<'agent.model_options'>>[1]['kind'],refresh:req.refresh===true});
  return {
   kind:req.kind,
   models:cat.models.map(m=>({id:m.id,label:m.label,efforts:[...m.efforts]})),
   ...(cat.source!==undefined?{source:cat.source}:{}),
   ...(cat.message!==undefined?{message:cat.message}:{}),
   ...(cat.cached!==undefined?{cached:cat.cached}:{}),
   ...(cat.fetchedAt!==undefined?{fetchedAt:cat.fetchedAt}:{}),
  };
 }catch{return {kind:req.kind,models:[],message:'unavailable'};}
}
function escape(){host?.focusTerminal(props.info.paneId);}
function engaged(value:boolean){
 if(!value)relay?.dispose();
 if(value)store.setFocused(props.info.id);
 else if(store.focusedDisplayId===props.info.id)store.setFocused(null);
}
function closing(element:HTMLElement){
 if(document.activeElement===element && store.focusedDisplayId===props.info.id)host?.focusTerminal(props.info.paneId);
}
</script>
<template>
 <div class="display-frame-wrap">
  <NativeFrame ref="frame" v-if="entry && !entry.collapsed" :key="entry.instance" :entry="entry" :manager="controller!.manager" :blocked="blocked" :head="head" :direct="direct" :terminal="terminal" :pick-agent="pickAgent" :fetch-agent-models="fetchAgentModels" external-controls @escape="escape" @closing="closing" @engaged="engaged" @open-terminal="onOpenTerminal" @terminal-bar="onTerminalBar" @navigate="onNavigate" />
  <p v-if="entry?.error" class="display-frame-note" role="status">表示を読み込めませんでした。</p>
 </div>
</template>
<style scoped>
.display-frame-wrap {
  position: relative;
  width: 100%;
  height: 100%;
  min-width: 0;
  min-height: 0;
}
.display-viewport-maximized{position:fixed;inset:0;margin:0;padding:0;border:0;width:100vw;height:100dvh;max-width:none;max-height:none;background:var(--soda-bg);overflow:hidden}.display-viewport-restore{position:absolute;bottom:8px;right:8px;z-index:10;padding:6px 10px;border:1px solid var(--soda-menu-border);background:var(--soda-menu-bg);color:var(--soda-fg);border-radius:6px}.display-frame {
  display: block;
  width: 100%;
  height: 100%;
  border: 0;
  background: var(--soda-bg, #1e1f29);
}
.native-component { position: absolute; overflow: hidden; }
/* 覆い: 操作を始める前の枠の上。ポインタのイベントは受けるが、枠の中へは届かない（アプリの DOM）。 */
.display-frame-cover {
  position: absolute;
  inset: 0;
  z-index: 1;
  background: transparent;
  cursor: default;
}
.display-frame-note {
  margin: 0;
  padding: 0.5em 0.8em;
  font-size: 0.85em;
  color: var(--soda-fg, #f8f8f2);
  opacity: 0.8;
}
.display-frame-redisplay {
  font: inherit;
  margin-left: 0.5em;
  color: inherit;
  background: transparent;
  border: 1px solid currentColor;
  border-radius: 4px;
  cursor: pointer;
}
</style>
