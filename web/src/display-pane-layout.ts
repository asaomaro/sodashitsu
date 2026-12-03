import type { DisplayView } from './display-client';
import type { LayoutPreferenceStore, Dock, Side, Edge } from './display-layout-preferences';
export interface FaceLayout { entry:DisplayView; placement:Dock; collapsed:boolean }
export interface AxisResult { first:number;second:number;autoFirst:boolean;autoSecond:boolean }
/** The larger side shrinks first; an equal pair shrinks the first side first. */
export function fitAxis(first:number|null,second:number|null,total:number,available:number,min:number):AxisResult {
 const max=Math.floor(Math.min(Math.floor(total/2),available));
 const out:AxisResult={first:0,second:0,autoFirst:false,autoSecond:false};
 if(max<min){out.autoFirst=first!==null;out.autoSecond=second!==null;return out;}
 const clamp=(v:number)=>Math.min(max,Math.max(min,Math.round(v)));
 let a=first===null?0:clamp(first),b=second===null?0:clamp(second);
 if(first!==null&&second!==null&&a+b>available){const aFirst=a>=b;const shrink=(firstSide:boolean)=>{if(firstSide)a=Math.max(min,available-b);else b=Math.max(min,available-a);};shrink(aFirst);if(a+b>available)shrink(!aFirst);if(a+b>available){out.autoFirst=true;a=0;b=clamp(second);}}
 out.first=a;out.second=b;return out;
}
export function resolveFaces(entries:readonly DisplayView[],store:LayoutPreferenceStore):FaceLayout[]{return entries.map(entry=>{const m=entry.metadata,p=store.face(m);const placement=m.kind==='panel'?(p?.placement??m.dock??store.value.defaults.dock??'right'):(p?.placement??m.edge??store.value.defaults.edge??'top');return {entry,placement,collapsed:p?.collapsed??(placement==='float'||m.collapsed)};});}
export interface PaneLayoutResult { compact:boolean; selected:Partial<Record<Side,string>>; compactSelected:string|null; sizes:Record<Side,number>; bandSizes:Record<Edge,number>; visible:Set<string>; autoHidden:Set<string> }
export function paneLayout(faces:readonly FaceLayout[],width:number,height:number,cell:readonly [number,number]|null,selection:Partial<Record<Side,string>>,compactChoice:string|null,store:LayoutPreferenceStore,terminal=true,chrome:readonly [number,number]=[0,0],bandChoice:string|null=null):PaneLayoutResult{
 const sides:Side[]=['left','right','top','bottom'],selected:Partial<Record<Side,string>>={},sizes:Record<Side,number>={left:0,right:0,top:0,bottom:0},bandSizes:Record<Edge,number>={top:0,bottom:0},visible=new Set<string>(),autoHidden=new Set<string>();
 const panels=faces.filter(f=>f.entry.metadata.kind==='panel'&&!f.collapsed),bands=faces.filter(f=>f.entry.metadata.kind==='band'&&!f.collapsed);
 const chosen=(group:FaceLayout[],id:string|undefined)=>group.find(f=>f.entry.metadata.id===id)??group[0];
 const groups={} as Record<Side,FaceLayout|undefined>;
 for(const s of sides){const f=chosen(panels.filter(p=>p.placement===s),selection[s]);groups[s]=f;if(f)selected[s]=f.entry.metadata.id;}
 const minW=terminal?(cell?cell[0]*40+chrome[0]:0):0,minH=terminal?(cell?cell[1]*10+chrome[1]:0):0;
 const preferred=bands.find(b=>b.entry.metadata.id===bandChoice);
 const wideBudget=Math.max(0,Math.floor(Math.min(height/3,height-minH)));
 const compact=(panels.length+bands.length>0&&(width<=420||(terminal&&!cell)))||(panels.length>0&&(width-minW<160||height-minH<96||(panels.some(f=>f.placement==='float')&&(width<248||height<128))))||(panels.length===0&&!!preferred&&height>0&&wideBudget===0);
 const compactFace=chosen(panels,compactChoice??undefined);const compactSelected=compactFace?.entry.metadata.id??null;
 function allocateBands(compactMode:boolean){
  bandSizes.top=0;bandSizes.bottom=0;for(const band of bands){visible.delete(band.entry.metadata.id);autoHidden.delete(band.entry.metadata.id);}
  let available=compactMode?Math.max(0,Math.floor(height/3)):wideBudget;
  if(preferred&&available>0){const allocation=Math.min(preferred.entry.metadata.size+65,available);visible.add(preferred.entry.metadata.id);bandSizes[edgeOf(preferred)]+=allocation;available-=allocation;}
  for(const band of bands){if(band===preferred)continue;const size=band.entry.metadata.size+65;if(size<=available){visible.add(band.entry.metadata.id);bandSizes[edgeOf(band)]+=size;available-=size;}else autoHidden.add(band.entry.metadata.id);}
  if(preferred&&!visible.has(preferred.entry.metadata.id))autoHidden.add(preferred.entry.metadata.id);
 }
 allocateBands(compact);
 if(compact){if(compactFace)visible.add(compactFace.entry.metadata.id);for(const p of panels)if(p!==compactFace)autoHidden.add(p.entry.metadata.id);return {compact,selected,compactSelected,sizes,bandSizes,visible,autoHidden};}
 const want=(s:Side)=>{const f=groups[s];return f?(store.side(f.entry.metadata,s)?.size??f.entry.metadata.size):null;};
 const bandHeight=bandSizes.top+bandSizes.bottom, remainingHeight=Math.max(0,height-bandHeight);
 const h=fitAxis(want('left'),want('right'),width,Math.max(0,width-minW),160),v=fitAxis(want('top'),want('bottom'),remainingHeight,Math.max(0,remainingHeight-minH),96);
 if(panels.some(f=>f.placement==='float')&&(width-h.first-h.second<248||remainingHeight-v.first-v.second<128)){
  allocateBands(true);if(compactFace)visible.add(compactFace.entry.metadata.id);for(const p of panels)if(p!==compactFace)autoHidden.add(p.entry.metadata.id);
  return {compact:true,selected,compactSelected,sizes,bandSizes,visible,autoHidden};
 }
 sizes.left=h.first;sizes.right=h.second;sizes.top=v.first;sizes.bottom=v.second;
 for(const s of sides){const f=groups[s];if(f){const hidden=(s==='left'?h.autoFirst:s==='right'?h.autoSecond:s==='top'?v.autoFirst:v.autoSecond);(hidden?autoHidden:visible).add(f.entry.metadata.id);}}
 for(const f of panels)if(f.placement==='float')visible.add(f.entry.metadata.id);else if(!visible.has(f.entry.metadata.id))autoHidden.add(f.entry.metadata.id);
 return {compact,selected,compactSelected,sizes,bandSizes,visible,autoHidden};
}
export function edgeOf(face:FaceLayout):Edge{return face.placement==='bottom'?'bottom':'top';}

/** Dock edge ties preserve the order top, bottom, left, right. */
export function dockZoneAt(box:{left:number;top:number;width:number;height:number},x:number,y:number,allowFloat=true):Dock|null {
 if(box.width<=0||box.height<=0||x<box.left||y<box.top||x>box.left+box.width||y>box.top+box.height)return null;
 const distances:[Side,number][]=[['top',(y-box.top)/box.height],['bottom',(box.top+box.height-y)/box.height],['left',(x-box.left)/box.width],['right',(box.left+box.width-x)/box.width]];
 let best=distances[0]!;for(const value of distances)if(value[1]<best[1])best=value;
 return best[1]<=.22?best[0]:allowFloat?'float':null;
}
export function floatEdgeZoneAt(box:{left:number;top:number;width:number;height:number},x:number,y:number):Side|null{
 if(box.width<=0||box.height<=0||x<box.left||y<box.top||x>box.left+box.width||y>box.top+box.height)return null;
 const d:[Side,number][]=[['top',y-box.top],['bottom',box.top+box.height-y],['left',x-box.left],['right',box.left+box.width-x]];
 let best=d[0]!;for(const value of d)if(value[1]<best[1])best=value;return best[1]<=16?best[0]:null;
}
