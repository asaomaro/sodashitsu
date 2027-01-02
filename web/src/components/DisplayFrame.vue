<script setup lang="ts">
import EmbeddedTerminal from '../../adopted/packages/web/src/components/EmbeddedTerminal.vue';
import type {EmbeddedTerminalPort} from '../../candidate/native-terminal-components';
import { readThemeVars } from '../../adopted/packages/web/src/display/themeVars';
import { computed, inject, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { displayFocusKey, type DisplayFocusLease } from '../display-focus';
import { FrameHost } from '../display-frame/host';
import {externalDisplayLink} from '../display-frame/link';
import type {PrefixChord,RelayKey,TerminalBarItem,TerminalOpenMode,NavigateRequest,AgentPickerSelection,AgentModelsCatalog} from '../display-frame/protocol';
import type { DisplayAttachment, DisplayClient, DisplayView } from '../display-client';
type Rect={x:number;y:number;width:number;height:number};
type TerminalFactory=(pane:string,current:()=>boolean,focused:(textarea:HTMLTextAreaElement)=>boolean,register:(textarea:HTMLTextAreaElement,current:()=>boolean)=>()=>void,failed:()=>void)=>EmbeddedTerminalPort;
const props=defineProps<{terminal?:TerminalFactory;entry:DisplayView;manager:DisplayClient;blocked:boolean;head?:HTMLElement;externalControls?:boolean;direct?:{prefix:PrefixChord;current:()=>boolean;start:()=>boolean;key:(input:RelayKey)=>boolean;activity:()=>boolean};pickAgent?:(req:{title?:string;kind?:string;model?:string;effort?:string;allow_unset?:boolean})=>Promise<AgentPickerSelection|null>;fetchAgentModels?:(req:{kind:string;refresh?:boolean})=>Promise<AgentModelsCatalog>}>();
const emit=defineEmits<{escape:[];problem:[];closing:[HTMLElement];engaged:[boolean];openTerminal:[string|null,TerminalOpenMode];terminalBar:[TerminalBarItem[]|null];navigate:[NavigateRequest]}>();
const focus=inject(displayFocusKey,null),engaged=ref(false),visible=ref(false);
const scripted=computed(()=>props.entry.metadata.format==='script-html');
let focusLease:DisplayFocusLease|null=null,visibility:IntersectionObserver|null=null;
const shell=ref<HTMLElement>(),restore=ref<HTMLButtonElement>();
const container=ref<HTMLElement>();let host:FrameHost|null=null,lease:DisplayAttachment|null=null,live=true;
let directRendered=false,directAttempted=false;
let rendered=false;const maximized=ref(false);
type Slot={slot:number;pane:string;interactive:boolean;rect:Rect|null;clip:Rect|null;port:EmbeddedTerminalPort};
const terminals=ref<Slot[]>([]);
function slotViewport(slot:Slot):Rect|null {
 const r=slot.rect,c=slot.clip,frame=host?.element;if(!r||!c||!frame)return null;
 const x=Math.max(0,r.x,c.x),y=Math.max(0,r.y,c.y);
 const width=Math.max(0,Math.min(frame.clientWidth,r.x+r.width,c.x+c.width)-x),height=Math.max(0,Math.min(frame.clientHeight,r.y+r.height,c.y+c.height)-y);
 return width>0&&height>0?{x,y,width,height}:null;
}
function slotCurrent(id:number){const slot=terminals.value.find(s=>s.slot===id);return !!slot&&currentFrame()&&!!slotViewport(slot);}
function mountTerminal(slot:number,pane:string,interactive:boolean){
 if(!props.terminal)return;
 const current=()=>slotCurrent(slot), focused=(textarea:HTMLTextAreaElement)=>current()&&engaged.value&&document.hasFocus()&&document.activeElement===textarea;
 const port=props.terminal(pane,current,focused,(textarea,valid)=>focusLease?.registerTerminal(textarea,valid)??(()=>{}),()=>{if(terminals.value.some(s=>s.slot===slot)){host?.terminalError(slot);terminals.value=terminals.value.filter(s=>s.slot!==slot);}});
 terminals.value.push({slot,pane,interactive,rect:null,clip:null,port});
}
function terminalGeometry(slot:number,rect:Rect,clip:Rect){const item=terminals.value.find(s=>s.slot===slot);if(item){item.rect=rect;item.clip=clip;}}
function unmountTerminal(slot:number){terminals.value=terminals.value.filter(s=>s.slot!==slot);}

let themeObserver:MutationObserver|null=null,lastTheme="";
function appearance(){return readThemeVars();}
function updateTheme(){if(!live||!host)return;const value=appearance(),encoded=JSON.stringify(value);if(encoded===lastTheme)return;lastTheme=encoded;host.updateTheme(value);}
let staticFocused=false,focusTimer:ReturnType<typeof setTimeout>|null=null,closingNotified=false;
function notifyClosing(element:HTMLIFrameElement) {
 if(!closingNotified && document.activeElement===element){closingNotified=true;emit('closing',element);}
}
function currentFrame(){return live&&!props.blocked&&visible.value&&rendered&&!!lease?.current()&&!!host?.element.isConnected&&document.visibilityState==='visible';}
function closeViewport(returnFocus=false,notify=true){
 const element=shell.value,frame=host?.element,active=document.activeElement;
 const wasOpen=!!element?.matches(':popover-open');
 const restoreFocus=returnFocus&&currentFrame()&&engaged.value&&(active===frame||active===restore.value);
 if(element?.matches(':popover-open'))element.hidePopover();element?.removeAttribute('popover');element?.classList.remove('display-viewport-maximized');maximized.value=false;
 if(wasOpen&&notify)host?.viewportState(false);
 if(restoreFocus)frame?.focus({preventScroll:true});
}
function restoreViewport(){closeViewport(true);}
function requestViewport(value:boolean){
 const h=host,element=shell.value;if(!h||!element)return;
 if(!value){if(currentFrame())closeViewport(true,false);h.viewportState(element.matches(':popover-open'));return;}
 const allowed=currentFrame()&&engaged.value&&document.hasFocus()&&document.activeElement===h.element&&navigator.userActivation?.isActive===true&&typeof element.showPopover==='function';
 if(!allowed){h.viewportState(element.matches(':popover-open'),'user-action-required');return;}
 try{element.setAttribute('popover','manual');element.classList.add('display-viewport-maximized');element.showPopover();maximized.value=true;}catch{element.removeAttribute('popover');element.classList.remove('display-viewport-maximized');h.viewportState(false,'user-action-required');return;}
 h.viewportState(element.matches(':popover-open'));
}
function requestLink(raw:string){
 const value=externalDisplayLink(raw),frame=host?.element;
 if(!value||!currentFrame()||(directRendered&&!currentDirect())||!scripted.value||!engaged.value||!frame||!document.hasFocus()||document.activeElement!==frame||navigator.userActivation?.isActive!==true)return;
 window.open(value,'_blank','noopener,noreferrer');
}
function onDocumentVisibility(){
 if(document.visibilityState!=='visible'){
  visible.value=false;closeViewport();host?.setVisible(false);focusLease?.setBlocked(true);
 } else if(visibility&&container.value) {
  // Re-observe to obtain actual intersection rather than restoring stale visibility.
  visibility.unobserve(container.value);visibility.observe(container.value);
 }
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
 document.addEventListener('visibilitychange',onDocumentVisibility);
 host=new FrameHost(container.value,props.entry.metadata.format==='script-html'?'script':'static',{
  ready:()=>{if(live)lease?.ready();},
  action:value=>{if(live&&!props.blocked)try{lease?.action(value);}catch{emit('problem');}},
  escape:()=>{if(live&&!props.blocked){if(scripted.value)focusLease?.escape();else emit('escape');}},
  prefixStart:()=>relayAllowed()?props.direct?.start()??false:false,
  prefixKey:input=>relayAllowed()?props.direct?.key(input)??false:false,
  viewportMaximize:requestViewport,
  openLink:requestLink,
  openTerminal:(paneId,mode)=>{if(live&&!props.blocked)emit('openTerminal',paneId,mode);},
  terminalBar:items=>{if(live)emit('terminalBar',items);},
  navigate:req=>{if(live&&!props.blocked)emit('navigate',req);},
  agentPick:req=>{
   if(!live||!props.pickAgent){host?.agentPickResult(req.request_id,null);return;}
   void props.pickAgent(req).then(sel=>{if(live)host?.agentPickResult(req.request_id,sel);}).catch(()=>{if(live)host?.agentPickResult(req.request_id,null);});
  },
  agentModels:req=>{
   if(!live||!props.fetchAgentModels){host?.agentModelsResult(req.request_id,{kind:req.kind,models:[],message:'unavailable'});return;}
   void props.fetchAgentModels(req).then(cat=>{if(live)host?.agentModelsResult(req.request_id,cat);}).catch(()=>{if(live)host?.agentModelsResult(req.request_id,{kind:req.kind,models:[],message:'unavailable'});});
  },
  terminalMount:mountTerminal,terminalGeometry,terminalUnmount:unmountTerminal,
  directActivity:()=>{if(currentDirect()&&props.direct?.activity())focusLease?.directActivity();},
  failed:reason=>{if(live)lease?.failed(reason);},
 });
 const currentHost=host;
 themeObserver=new MutationObserver(updateTheme);
 themeObserver.observe(document.documentElement,{attributes:true,attributeFilter:['style','data-theme','data-button-theme']});
 currentHost.element.setAttribute('data-display-frame','');
 if(scripted.value)currentHost.element.setAttribute('data-display-script','');
 lease=props.manager.attach(props.entry.metadata,{
  render:(format,content)=>{const accepted=currentHost.render(format,content,appearance(),typeof shell.value?.showPopover==='function',props.direct?.prefix,props.terminal?{input:true}:undefined);rendered=accepted;directRendered=accepted&&!!props.direct;tryDirect();focusLease?.check();return accepted;},
  data:raw=>currentHost.data(raw),close:()=>{closeViewport();rendered=false;notifyClosing(currentHost.element);focusLease?.close();currentHost.close();},
 });
 if(scripted.value){
  if(!focus)lease?.failed('unsupported');
  else focusLease=focus.attach(props.entry.metadata.pane_id,currentHost.element,()=>props.head??null,()=>lease?.failed('focus_steal'),value=>{engaged.value=value;emit('engaged',value);currentHost.element.tabIndex=value?0:-1;},props.direct ? ()=>props.direct?.current()??false : undefined,()=>restore.value??null);
  focusLease?.setBlocked(props.blocked||!visible.value);
 }
 if(!scripted.value){document.addEventListener('focusin',scheduleStaticFocus,true);window.addEventListener('blur',scheduleStaticFocus);}
 host.setVisible(false);
 visibility=new IntersectionObserver(entries=>{
  if(!live||host!==currentHost)return;
  const observed=entries.find(entry=>entry.target===container.value);if(!observed)return;
  visible.value=observed.isIntersecting&&observed.intersectionRect.width>0&&observed.intersectionRect.height>0;
  if(!visible.value)closeViewport();
  currentHost.setVisible(visible.value&&!props.blocked);focusLease?.setBlocked(props.blocked||!visible.value);tryDirect();
 });
 visibility.observe(container.value);
});
function engage(event:Event){focusLease?.engage(event);}
function end(){focusLease?.escape();}
function embeddedEscape(){
 focusLease?.escape();
 shell.value?.closest('[data-display-float]')?.dispatchEvent(new CustomEvent('display-escape',{bubbles:true}));
 emit('escape');
}
function focusInside(){if(!scripted.value&&!props.blocked&&visible.value)host?.element.focus({preventScroll:true});}
defineExpose({engage,end,focusInside});
watch(()=>props.direct ? JSON.stringify(props.direct.prefix) : null,key=>{const prefix=props.direct?.prefix;if(key&&prefix&&directRendered)host?.updatePrefix(prefix);});
watch(()=>props.blocked,value=>{if(value)closeViewport();host?.setVisible(visible.value&&!value);focusLease?.setBlocked(value||!visible.value);});
onBeforeUnmount(()=>{
 if(host)notifyClosing(host.element);
 closeViewport();live=false;themeObserver?.disconnect();themeObserver=null;if(focusTimer!==null)clearTimeout(focusTimer);focusTimer=null;
 document.removeEventListener('visibilitychange',onDocumentVisibility);
 document.removeEventListener('focusin',scheduleStaticFocus,true);window.removeEventListener('blur',scheduleStaticFocus);
 visibility?.disconnect();visibility=null;focusLease?.close();focusLease=null;
 if(staticFocused){staticFocused=false;emit('engaged',false);}
 lease?.close();lease=null;host?.close();host=null;
});
</script>
<template><div ref="shell" class="display-frame-shell" :class="{'display-viewport-maximized':maximized}">
 <div ref="container" class="display-frame" :data-display-engaged="scripted ? (engaged ? '1' : '0') : undefined" :inert="blocked||(scripted&&!engaged&&!direct)||undefined" />
 <template v-for="slot in terminals" :key="slot.slot">
  <div v-if="slotViewport(slot) && currentFrame()" class="native-component" data-native-component :style="{left:slotViewport(slot)!.x+'px',top:slotViewport(slot)!.y+'px',width:slotViewport(slot)!.width+'px',height:slotViewport(slot)!.height+'px'}">
   <div :style="{position:'absolute',left:(slot.rect!.x-slotViewport(slot)!.x)+'px',top:(slot.rect!.y-slotViewport(slot)!.y)+'px',width:slot.rect!.width+'px',height:slot.rect!.height+'px'}">
    <EmbeddedTerminal :pane-id="slot.pane" :interactive="slot.interactive" :enabled="engaged" :can-input="()=>slotCurrent(slot.slot) && engaged" :native-port="slot.port" @escape="embeddedEscape" />
   </div>
  </div>
 </template>
 <button v-if="maximized" ref="restore" type="button" class="display-viewport-restore" data-display-viewport-restore data-assistant-action @mousedown.prevent @click="restoreViewport">元の表示へ戻す</button>
 <button v-if="!externalControls&&scripted&&!engaged" class="display-engage" :disabled="blocked||!visible||entry.phase!=='ready'" @click="engage">操作を始める</button>

</div></template>

<style scoped>

.native-component { position:absolute;overflow:hidden; }
.display-frame-shell { position:relative; width:100%;height:100%;min-width:0;min-height:0; }
.display-viewport-maximized{position:fixed;inset:0;margin:0;padding:0;border:0;width:100vw;height:100dvh;max-width:none;max-height:none;background:var(--soda-bg);overflow:hidden}.display-viewport-restore{position:absolute;bottom:8px;right:8px;z-index:10;padding:6px 10px;border:1px solid var(--soda-menu-border);background:var(--soda-menu-bg);color:var(--soda-fg);border-radius:6px}
.display-frame { width:100%;height:100%; }
.display-frame :deep(iframe) { display:block;width:100%;height:100%;border:0;background:var(--soda-bg,#1e1f29); }
.display-engage { position:absolute;inset:0;margin:auto;width:max-content;height:max-content; }
</style>
