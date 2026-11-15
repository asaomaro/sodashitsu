<script setup lang="ts">
import { computed,onBeforeUnmount,onMounted,ref,watch } from 'vue';
import type { Layout,UUID } from '../protocol';
const props=defineProps<{layout:Layout;disabled:boolean}>();
const emit=defineEmits<{resizeSplit:[UUID,number]}>();
defineSlots<{pane(props:{id:UUID}):unknown}>();
type Split=Extract<Layout,{kind:'split'}>;
interface Box {x:number;y:number;width:number;height:number}
interface Divider {node:Split;parent:Box;box:Box;ratio:number}
const host=ref<HTMLElement>(),size=ref({width:0,height:0}),preview=ref<{id:UUID;ratio:number}|null>(null);
let pointer:number|null=null,captured:HTMLElement|null=null,drag:Divider|null=null,observer:ResizeObserver|null=null;
function minimum(node:Layout):{width:number;height:number}{
 if(node.kind==='pane')return{width:180,height:120};
 const first=minimum(node.first),second=minimum(node.second);
 return node.direction==='right'?{width:first.width+second.width+8,height:Math.max(first.height,second.height)}:{width:Math.max(first.width,second.width),height:first.height+second.height+8};
}
const limits=computed(()=>minimum(props.layout));
function firstPane(node:Layout):UUID{return node.kind==='pane'?node.pane_id:firstPane(node.first);}
const projection=computed(()=>{
 const panes:{id:UUID;box:Box}[]=[],dividers:Divider[]=[];
 function visit(node:Layout,box:Box){
  if(node.kind==='pane'){panes.push({id:node.pane_id,box});return;}
  const right=node.direction==='right',first=minimum(node.first),second=minimum(node.second),length=(right?box.width:box.height)-8;
  const ratio=preview.value?.id===node.id?preview.value.ratio:node.ratio;
  const extent=Math.max(right?first.width:first.height,Math.min(length-(right?second.width:second.height),length*ratio));
  const a={...box,[right?'width':'height']:extent},bar=right?{x:box.x+extent,y:box.y,width:8,height:box.height}:{x:box.x,y:box.y+extent,width:box.width,height:8};
  const b=right?{x:bar.x+8,y:box.y,width:length-extent,height:box.height}:{x:box.x,y:bar.y+8,width:box.width,height:length-extent};
  dividers.push({node,parent:box,box:bar,ratio});visit(node.first,a);visit(node.second,b);
 }
 visit(props.layout,{x:0,y:0,width:Math.max(limits.value.width,size.value.width),height:Math.max(limits.value.height,size.value.height)});
 return{panes,dividers};
});
const boxStyle=(box:Box)=>({left:box.x+'px',top:box.y+'px',width:box.width+'px',height:box.height+'px'});
function cancel(){preview.value=null;const target=captured,id=pointer;captured=null;pointer=null;drag=null;if(id!==null&&target?.hasPointerCapture(id))target.releasePointerCapture(id);}
function commit(){const value=preview.value;if(value&&!props.disabled)emit('resizeSplit',value.id,value.ratio);cancel();}
function clamp(value:number){return Math.max(0.05,Math.min(0.95,value));}
function move(event:PointerEvent){
 if(pointer!==event.pointerId||!drag||!host.value)return;
 const origin=host.value.getBoundingClientRect(),right=drag.node.direction==='right';
 const length=(right?drag.parent.width:drag.parent.height)-8;
 const position=right?event.clientX-origin.left-drag.parent.x-4:event.clientY-origin.top-drag.parent.y-4;
 if(length>0)preview.value={id:drag.node.id,ratio:clamp(position/length)};event.preventDefault();event.stopPropagation();
}
function down(event:PointerEvent,divider:Divider){
 if(props.disabled||event.button!==0)return;cancel();const target=event.currentTarget as HTMLElement;
 // focus() synchronously blurs the previous separator, whose cancel handler
 // must run before this gesture takes ownership of pointer capture.
 target.focus();pointer=event.pointerId;drag=divider;captured=target;
 target.setPointerCapture(pointer);event.preventDefault();event.stopPropagation();
}
function up(event:PointerEvent){if(pointer!==event.pointerId)return;event.preventDefault();event.stopPropagation();commit();}
function key(event:KeyboardEvent,divider:Divider){
 if(props.disabled)return;
 const keys=divider.node.direction==='right'?['ArrowLeft','ArrowRight']:['ArrowUp','ArrowDown'];
 if(![...keys,'Home','End','Enter','Escape'].includes(event.key))return;
 event.preventDefault();event.stopPropagation();
 if(event.key==='Escape'){cancel();return;}if(event.key==='Enter'){commit();return;}
 preview.value={id:divider.node.id,ratio:clamp(event.key==='Home'?0.05:event.key==='End'?0.95:divider.ratio+(event.key===keys[0]?-0.02:0.02))};
}
watch(()=>JSON.stringify(props.layout),cancel);watch(()=>props.disabled,value=>{if(value)cancel();});
onMounted(()=>{observer=new ResizeObserver(entries=>{const box=entries[0]?.contentRect;if(box)size.value={width:box.width,height:box.height};});if(host.value)observer.observe(host.value);});
onBeforeUnmount(()=>{cancel();observer?.disconnect();});
</script>
<template>
 <div ref="host" class="pane-layout" :style="{minWidth:limits.width+'px',minHeight:limits.height+'px'}">
  <div v-for="pane in projection.panes" :key="pane.id" class="layout-leaf" :style="boxStyle(pane.box)"><slot name="pane" :id="pane.id" /></div>
  <div v-for="divider in projection.dividers" :key="divider.node.id" role="separator" :tabindex="disabled?-1:0" :aria-disabled="disabled" :aria-label="`端末 ${firstPane(divider.node.first).slice(0,8)} 側の分割比率`" :aria-orientation="divider.node.direction==='right'?'vertical':'horizontal'" :aria-controls="`layout-${firstPane(divider.node.first)}`" :aria-valuenow="Math.round(divider.ratio*100)" :aria-valuemin="Math.min(5,Math.round(divider.node.ratio*100))" :aria-valuemax="Math.max(95,Math.round(divider.node.ratio*100))" :aria-valuetext="`${Math.round(divider.ratio*100)}%、矢印で調整、Enterで保存、Escapeで取り消し`" :data-split-id="divider.node.id" class="pane-separator" :class="divider.node.direction" :style="boxStyle(divider.box)" @pointerdown="down($event,divider)" @pointermove="move" @pointerup="up" @pointercancel="cancel" @lostpointercapture="cancel" @keydown="key($event,divider)" @blur="cancel" />
 </div>
</template>
