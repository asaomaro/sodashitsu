import type { DirectTerminal as Terminal } from '../src/direct-terminal';
import type { KeyboardEventLike } from '@sodashitsu/client-core';
import type { TerminalRegistry } from '../adopted/packages/web/src/term/TerminalRegistry';
import { kittyKey, textInput, utf8Mouse } from '../src/keyboard';
import type { MouseBridge } from '../adopted/packages/web/src/term/MouseBridge';
import type { Client } from '../src/client';
import type { Snapshot } from '../src/protocol';

/** Used only after the adopted router has passed the physical event through. */
export class NativeKeyboardInput {
  private readonly pressed=new Map<string,{term:Terminal;current:()=>boolean}>();
  private layout:ReadonlyMap<string,string>|undefined;
  private readonly mousePressed=new Map<string,Set<number>>();
  private ownerCache: { pane:string; term:Terminal; registry:TerminalRegistry; run:string; epoch:number;
    connection:string|null; current:()=>boolean; retire:()=>void }|undefined;
  constructor(private readonly client:Client,private readonly registry:()=>TerminalRegistry,
    private readonly painted:(pane:string)=>Snapshot|null,private readonly allowed:(pane:string)=>boolean) {
    const keyboard=(navigator as Navigator&{keyboard?:{getLayoutMap:()=>Promise<ReadonlyMap<string,string>>}}).keyboard;
    void keyboard?.getLayoutMap().then(layout=>{this.layout=layout;}).catch(()=>{});
    document.addEventListener('mouseup',event=>{for(const [pane,pressed] of this.mousePressed){const element=this.registry().get(pane)?.term.element;
      if(!element||!(event.target instanceof Node)||!element.contains(event.target)){pressed.delete(event.button);if(!pressed.size)this.mousePressed.delete(pane);}}},true);
  }
  reset():void {this.pressed.clear();this.mousePressed.clear();this.ownerCache?.retire();this.ownerCache=undefined;}
  private owner(pane:string,term:Terminal) {
    const registry=this.registry(),snapshot=this.painted(pane),run=snapshot?.header.run_id;
    if(!snapshot||!run||registry.get(pane)?.term!==term||!registry.isVisible(pane)||!this.allowed(pane)||
       this.client.activePaneId!==pane||document.activeElement!==term.textarea||!this.client.canResize(pane,run)){
      if(this.ownerCache&&!this.ownerCache.current()){this.ownerCache.retire();this.ownerCache=undefined;}return null;
    }
    const epoch=this.client.appGeneration,connection=this.client.connectionId;
    if(!this.ownerCache||this.ownerCache.pane!==pane||this.ownerCache.term!==term||this.ownerCache.registry!==registry||
       this.ownerCache.run!==run||this.ownerCache.epoch!==epoch||this.ownerCache.connection!==connection||!this.ownerCache.current()){
      this.ownerCache?.retire();
      let retired=false;
      const current=()=>{
        if(retired)return false;
        const valid=this.client.appGeneration===epoch&&this.client.connectionId===connection&&registry.get(pane)?.term===term&&
          registry.isVisible(pane)&&this.allowed(pane)&&this.client.activePaneId===pane&&document.activeElement===term.textarea&&this.client.canResize(pane,run);
        if(!valid)retired=true;
        return valid;
      };
      this.ownerCache={pane,term,registry,run,epoch,connection,current,retire:()=>{retired=true;}};
    }
    // Always use this call's freshly painted snapshot for key mode encoding.
    return {snapshot,current:this.ownerCache.current};
  }
  key(event:KeyboardEventLike,term:Terminal,pane:string):boolean|null {
    if(event.isComposing||event.keyCode===229||event.key==='Dead'||event.key==='Process'||event.getModifierState?.('AltGraph')||
       event.metaKey&&['KeyC','KeyV','KeyA'].includes(event.code)||event.ctrlKey&&event.shiftKey&&['KeyC','KeyV'].includes(event.code)) {
      if(event.type==='keyup')this.pressed.delete(event.code);return null;
    }
    const key=event as unknown as KeyboardEvent,owner=this.owner(pane,term),prior=this.pressed.get(event.code);
    if(event.type==='keyup') {
      this.pressed.delete(event.code);
      if(!prior||prior.term!==term||!prior.current()||!owner)return null;
    } else if(event.type!=='keydown'||!owner)return null;
    const result=kittyKey(key,owner!.snapshot.header.input,this.layout);
    if(result===null)return null;
    if(event.type==='keydown'&&event.repeat&&(!prior||prior.term!==term||!prior.current()))return false;
    if(event.type==='keydown'&&result)this.pressed.set(event.code,{term,current:owner!.current});
    if(result)try{this.client.input(pane,new TextEncoder().encode(result),owner!.current);}catch(error){this.client.report(error);}
    return false;
  }
  text(pane:string,data:string,paste:boolean):boolean {
    if(paste||/[\x00-\x1f\x7f-\x9f]/u.test(data))return false;
    const term=this.registry().get(pane)?.term;if(!term)return false;const owner=this.owner(pane,term);if(!owner)return false;
    const encoded=textInput(data,owner.snapshot.header.input);if(encoded===data)return false;
    try{this.client.input(pane,new TextEncoder().encode(encoded),owner.current);}catch(error){this.client.report(error);}return true;
  }
  mouse(pane:string,term:Terminal,bridge:Pick<MouseBridge,'ownsMouseEvent'>,event:MouseEvent|WheelEvent):void {
    if(event.defaultPrevented||event.shiftKey||bridge.ownsMouseEvent(event))return;
    const owner=this.owner(pane,term),mode=owner?.snapshot.header.input;
    if(!owner||!mode?.mouse_utf8||mode.mouse_sgr||!(mode.mouse_click||mode.mouse_drag||mode.mouse_motion))return;
    if(event.type==='mousemove'&&!mode.mouse_motion&&(!mode.mouse_drag||!event.buttons))return;
    const pressed=this.mousePressed.get(pane)??new Set<number>();
    if(event.type==='mouseup'&&!pressed.has(event.button))return;
    const rect=term.element?.querySelector('.xterm-screen')?.getBoundingClientRect();if(!rect||rect.width<=0||rect.height<=0)return;
    const x=Math.floor((event.clientX-rect.left)/(rect.width/term.cols))+1,y=Math.floor((event.clientY-rect.top)/(rect.height/term.rows))+1;
    if(x<1||y<1||x>term.cols||y>term.rows)return;
    let button=event.type==='wheel'?((event as WheelEvent).deltaY<0?64:65):event.type==='mouseup'?3:event.type==='mousemove'?(event.buttons&1?0:event.buttons&4?1:event.buttons&2?2:3)+32:event.button===1?1:event.button===2?2:0;
    button|=(event.altKey?8:0)|(event.ctrlKey?16:0);
    if(event.type==='mousedown'){pressed.add(event.button);this.mousePressed.set(pane,pressed);}else if(event.type==='mouseup'){pressed.delete(event.button);if(!pressed.size)this.mousePressed.delete(pane);}
    event.preventDefault();event.stopImmediatePropagation();
    try{this.client.input(pane,utf8Mouse(button,x,y),owner.current);}catch(error){this.client.report(error);}
  }
}
