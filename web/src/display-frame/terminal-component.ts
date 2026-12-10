import type {ComponentRect} from './protocol';

type Transport={terminalMount(slot:number,pane:string,interactive:boolean):boolean;terminalGeometry(slot:number,rect:ComponentRect,clip:ComponentRect):void;terminalUnmount(slot:number):void};
/** A bounded tracker in the isolated author realm; its slots are references, not grants. */
export function terminalComponents(win:Window & typeof globalThis, transport:Transport, notify:(value:unknown)=>void) {
 const apply=Reflect.apply.bind(Reflect),keys=Object.keys,create=Object.create,freeze=Object.freeze,define=Object.defineProperty;
 const stringify=JSON.stringify.bind(JSON),string=String,number=Number,finite=Number.isFinite.bind(Number),min=Math.min.bind(Math),max=Math.max.bind(Math);
 const element=win.Element,hasInstance=Function.prototype[Symbol.hasInstance],bounds=win.Element.prototype.getBoundingClientRect;
 const parent=Object.getOwnPropertyDescriptor(win.Node.prototype,'parentElement')?.get,connected=Object.getOwnPropertyDescriptor(win.Node.prototype,'isConnected')?.get;
 const style=win.getComputedStyle.bind(win),getProperty=win.CSSStyleDeclaration.prototype.getPropertyValue;
 const rectProto=win.DOMRectReadOnly.prototype,rectGet=(name:string)=>Object.getOwnPropertyDescriptor(rectProto,name)?.get;
 const gx=rectGet('x'),gy=rectGet('y'),gw=rectGet('width'),gh=rectGet('height');
 const lookup=(target:object,name:string):(()=>unknown)|undefined=>{for(let current:object|null=target;current;current=Object.getPrototypeOf(current)){const d=Object.getOwnPropertyDescriptor(current,name);if(d)return d.get;}return undefined;};
 const innerWidth=lookup(win,'innerWidth'),innerHeight=lookup(win,'innerHeight');
 const raf=win.requestAnimationFrame.bind(win),cancel=win.cancelAnimationFrame.bind(win);
 const uuidTest=RegExp.prototype.test.bind(/^(?!00000000-0000-0000-0000-000000000000$)[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/);
 const get=(getter:(()=>unknown)|undefined,value:unknown)=>getter?apply(getter,value,[]):undefined;
 const prop=(value:CSSStyleDeclaration,name:string)=>apply(getProperty,value,[name]) as string;
 const size=(v:unknown):number=>typeof v==='number'&&finite(v)?max(-32768,min(32768,v)):0;
 const measure=(value:Element):ComponentRect=>{const r=apply(bounds,value,[]) as DOMRect;return {x:size(get(gx,r)),y:size(get(gy,r)),width:max(0,size(get(gw,r))),height:max(0,size(get(gh,r)))};};
 type Entry={element:Element;last:string;error:boolean};
 const entries:Record<string,Entry>=create(null);let serial=0,count=0,frame:number|null=null,closed=false,available=false,input=false;
 const schedule=()=>{if(!closed&&count&&frame===null)frame=raf(tick);};
 function tick(){
  frame=null;if(closed)return;
  const ids=keys(entries);
  for(let i=0;i<ids.length;i++){
   const id=ids[i]!,entry=entries[id];if(!entry)continue;
   let rect:ComponentRect,clip:ComponentRect;
   try {
    rect=measure(entry.element);let left=0,top=0,right=max(0,size(innerWidth?get(innerWidth,win):win.innerWidth)),bottom=max(0,size(innerHeight?get(innerHeight,win):win.innerHeight));
    let node=entry.element as Element|null,hidden=!get(connected,entry.element),depth=0;
    while(node){
      if(++depth>256){hidden=true;break;}
      const css=style(node),display=prop(css,'display'),visibility=prop(css,'visibility');
      if(display==='none'||visibility==='hidden'||visibility==='collapse')hidden=true;
      if(node!==entry.element){const r=measure(node);if(prop(css,'overflow-x')!=='visible'){left=max(left,r.x);right=min(right,r.x+r.width);}if(prop(css,'overflow-y')!=='visible'){top=max(top,r.y);bottom=min(bottom,r.y+r.height);}}
      node=get(parent,node) as Element|null;
    }
    clip={x:size(left),y:size(top),width:hidden?0:max(0,min(32768,right-left)),height:hidden?0:max(0,min(32768,bottom-top))};
    if(!rect.width||!rect.height){clip.width=0;clip.height=0;}
   } catch {rect={x:0,y:0,width:0,height:0};clip={x:0,y:0,width:0,height:0};}
   const signature=stringify([rect,clip]);if(signature!==entry.last){entry.last=signature;transport.terminalGeometry(number(id),rect,clip);}
  }
  schedule();
 }
 return {
  configure(value:{input:boolean}|undefined){available=!!value;input=value?.input===true;},
  mount(kind:unknown,target:unknown,options:unknown):unknown {
   if(closed||!available||kind!=='terminal'||count>=4||serial>=4294967295||!target||!options||typeof options!=='object')return null;
   try {
    if(!apply(hasInstance,element,[target]))return null;
    const pane=(options as {paneId?:unknown}).paneId,interactive=(options as {interactive?:unknown}).interactive;
    if(typeof pane!=='string'||!uuidTest(pane)||(interactive!==undefined&&typeof interactive!=='boolean')||(interactive===true&&!input))return null;
    const slot=++serial;if(!transport.terminalMount(slot,pane,interactive===true))return null;
    entries[string(slot)]={element:target as Element,last:'',error:false};count++;schedule();let disposed=false;
    const result= create(null);define(result,'dispose',{value:()=>{if(disposed)return;disposed=true;if(!entries[string(slot)])return;delete entries[string(slot)];count--;transport.terminalUnmount(slot);if(!count&&frame!==null){cancel(frame);frame=null;}},enumerable:true});return freeze(result);
   } catch{return null;}
  },
  error(slot:number,error:'pane_not_available'){const entry=entries[string(slot)];if(!entry||entry.error)return;entry.error=true;const value=create(null);define(value,'type',{value:'component-error',enumerable:true});define(value,'id',{value:string(slot),enumerable:true});define(value,'error',{value:error,enumerable:true});notify(freeze(value));},
  close(){if(closed)return;closed=true;if(frame!==null)cancel(frame);frame=null;for(const id of keys(entries))delete entries[id];count=0;},
 };
}
