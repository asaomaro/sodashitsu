import { uuid, type UUID } from './protocol';
import type { DisplayMetadata } from './displays';
export type Dock = 'left'|'right'|'top'|'bottom'|'float';
export type Side = Exclude<Dock,'float'>;
export type Edge = 'top'|'bottom';
export interface Rect { x:number; y:number; width:number; height:number }
export interface FacePreference { pane:UUID; run:UUID; kind:'panel'|'band'; name:string; placement?:Dock; collapsed?:boolean; rect?:Rect; updated:number }
export interface SidePreference { pane:UUID; run:UUID; side:Side; size:number; updated:number }
export interface LayoutPreferences { version:1; defaults:{dock?:Dock;edge?:Edge}; faces:FacePreference[]; sides:SidePreference[] }
export const layoutStorageKey='soda.display-layout.v1';
const docks:Dock[]=['left','right','top','bottom','float'], sides:Side[]=['left','right','top','bottom'];
const empty=():LayoutPreferences=>({version:1,defaults:{},faces:[],sides:[]});
const int=(v:unknown,min:number,max:number):v is number=>Number.isSafeInteger(v)&&Number(v)>=min&&Number(v)<=max;
const record=(v:unknown):v is Record<string,unknown>=>!!v&&typeof v==='object'&&!Array.isArray(v);
const keys=(v:Record<string,unknown>,allowed:string[])=>Object.keys(v).every(k=>allowed.includes(k));
const ident=(v:unknown):v is UUID=>{try{uuid(v);return true;}catch{return false;}};
const faceKey=(v:Pick<FacePreference,'pane'|'run'|'kind'|'name'>)=>JSON.stringify([v.pane,v.run,v.kind,v.name]);
const sideKey=(v:Pick<SidePreference,'pane'|'run'|'side'>)=>JSON.stringify([v.pane,v.run,v.side]);
const validRect=(v:unknown):v is Rect=>record(v)&&keys(v,['x','y','width','height'])&&int(v.x,0,8192)&&int(v.y,0,8192)&&int(v.width,1,8192)&&int(v.height,1,8192);
function face(v:unknown):v is FacePreference { return record(v)&&keys(v,['pane','run','kind','name','placement','collapsed','rect','updated'])&&ident(v.pane)&&ident(v.run)&&(v.kind==='panel'||v.kind==='band')&&typeof v.name==='string'&&/^[A-Za-z0-9_-]{1,32}$/.test(v.name)&&int(v.updated,0,Number.MAX_SAFE_INTEGER)&&(v.placement===undefined||(v.kind==='panel'?docks.includes(v.placement as Dock):v.placement==='top'||v.placement==='bottom'))&&(v.collapsed===undefined||typeof v.collapsed==='boolean')&&(v.rect===undefined||(v.kind==='panel'&&validRect(v.rect))); }
function side(v:unknown):v is SidePreference {return record(v)&&keys(v,['pane','run','side','size','updated'])&&ident(v.pane)&&ident(v.run)&&sides.includes(v.side as Side)&&int(v.size,96,8192)&&int(v.updated,0,Number.MAX_SAFE_INTEGER);}
function bounded<T extends {updated:number}>(rows:T[],limit:number,key:(v:T)=>string):T[]{const out=new Map<string,T>(); for(const row of [...rows].sort((a,b)=>b.updated-a.updated||(key(a)<key(b)?-1:key(a)>key(b)?1:0))) if(!out.has(key(row))&&out.size<limit)out.set(key(row),row);return [...out.values()];}
export function decodeLayout(raw:string|null):LayoutPreferences {try{if(!raw||new TextEncoder().encode(raw).length>192*1024)return empty();const v:unknown=JSON.parse(raw);if(!record(v)||!keys(v,['version','defaults','faces','sides'])||v.version!==1||!record(v.defaults)||!keys(v.defaults,['dock','edge'])||!Array.isArray(v.faces)||!Array.isArray(v.sides))return empty();const defaults:LayoutPreferences['defaults']={};if(v.defaults.dock!==undefined){if(!docks.includes(v.defaults.dock as Dock))return empty();defaults.dock=v.defaults.dock as Dock;}if(v.defaults.edge!==undefined){if(v.defaults.edge!=='top'&&v.defaults.edge!=='bottom')return empty();defaults.edge=v.defaults.edge;}return {version:1,defaults,faces:bounded(v.faces.filter(face),256,faceKey),sides:bounded(v.sides.filter(side),128,sideKey)};}catch{return empty();}}
export class LayoutPreferenceStore {
 value:LayoutPreferences=empty(); unsaved=false; private listeners=new Set<()=>void>(); private storage:Storage|null;
 constructor(storage?:Storage|null){this.storage=null;try{this.storage=storage===undefined?(typeof localStorage==='undefined'?null:localStorage):storage;this.value=decodeLayout(this.storage?.getItem(layoutStorageKey)??null);}catch{this.unsaved=true;}}
 subscribe(fn:()=>void){this.listeners.add(fn);return()=>this.listeners.delete(fn);}
 private notify(){for(const fn of this.listeners)fn();}
 receive(raw:string|null){this.value=decodeLayout(raw);this.unsaved=false;this.notify();}
 private change(edit:(v:LayoutPreferences)=>void){let value=this.value;if(!this.unsaved)try{value=decodeLayout(this.storage?.getItem(layoutStorageKey)??null);}catch{this.unsaved=true;}value=structuredClone(value);edit(value);value.faces=bounded(value.faces,256,faceKey);value.sides=bounded(value.sides,128,sideKey);let raw=JSON.stringify(value);while(new TextEncoder().encode(raw).length>192*1024&&(value.faces.length||value.sides.length)){if(!value.sides.length||(value.faces.length>0&&(value.faces.at(-1)?.updated??0)<=(value.sides.at(-1)?.updated??0)))value.faces.pop();else value.sides.pop();raw=JSON.stringify(value);}this.value=value;try{if(!this.storage)throw new Error();this.storage.setItem(layoutStorageKey,raw);this.unsaved=false;}catch{this.unsaved=true;}this.notify();}
 face(m:DisplayMetadata){return this.value.faces.find(v=>faceKey(v)===faceKey({pane:m.pane_id,run:m.owner.run_id,kind:m.kind,name:m.name}));}
 side(m:DisplayMetadata,s:Side){return this.value.sides.find(v=>v.pane===m.pane_id&&v.run===m.owner.run_id&&v.side===s);}
 setFace(m:DisplayMetadata,patch:Partial<Pick<FacePreference,'placement'|'collapsed'|'rect'>>){this.change(v=>{const key={pane:m.pane_id,run:m.owner.run_id,kind:m.kind,name:m.name};const old=v.faces.find(row=>faceKey(row)===faceKey(key));v.faces=v.faces.filter(row=>faceKey(row)!==faceKey(key));const next={...key,...old,...patch,updated:Date.now()};if(face(next))v.faces.push(next);});}
 clearFace(m:DisplayMetadata){this.change(v=>{v.faces=v.faces.filter(row=>faceKey(row)!==faceKey({pane:m.pane_id,run:m.owner.run_id,kind:m.kind,name:m.name}));});}
 setSide(m:DisplayMetadata,s:Side,size:number){this.change(v=>{v.sides=v.sides.filter(row=>sideKey(row)!==sideKey({pane:m.pane_id,run:m.owner.run_id,side:s}));const row={pane:m.pane_id,run:m.owner.run_id,side:s,size:Math.round(size),updated:Date.now()};if(side(row))v.sides.push(row);});}
 clearSide(m:DisplayMetadata,s:Side){this.change(v=>{v.sides=v.sides.filter(row=>sideKey(row)!==sideKey({pane:m.pane_id,run:m.owner.run_id,side:s}));});}
 defaults(dock:Dock,edge:Edge){this.change(v=>{v.defaults={dock,edge};});}
 reset(){this.change(v=>{Object.assign(v,empty());});}
}
