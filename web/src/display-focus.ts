import type { InjectionKey } from 'vue';
import type { UUID } from './protocol';
const WINDOW_MS=60_000,COOLDOWN_MS=300_000,HISTORY_LIMIT=64;
interface History { attempts:number[]; until:number }
/** Monotonic, bounded pane policy. Changing a face/version cannot clear a pane cooldown. */
export class FocusBudget {
 readonly #history=new Map<UUID,History>();#overflowUntil=0;
 constructor(readonly now:()=>number){}
 #prune(){const now=this.now();for(const [pane,history] of this.#history){history.attempts=history.attempts.filter(time=>now-time<WINDOW_MS);if(history.until<=now&&!history.attempts.length)this.#history.delete(pane);}}
 blocked(pane:UUID):boolean{this.#prune();const now=this.now();return this.#overflowUntil>now||(this.#history.get(pane)?.until??0)>now;}
 strike(pane:UUID):boolean{
  if(this.blocked(pane))return true;
  let history=this.#history.get(pane);
  if(!history){if(this.#history.size>=HISTORY_LIMIT){this.#overflowUntil=this.now()+COOLDOWN_MS;return true;}history={attempts:[],until:0};this.#history.set(pane,history);}
  history.attempts.push(this.now());if(history.attempts.length>=3){history.until=this.now()+COOLDOWN_MS;history.attempts=[];return true;}return false;
 }
}
interface Entry {pane:UUID;frame:HTMLIFrameElement;head:()=>HTMLElement|null;failed:()=>void;changed:(engaged:boolean)=>void;blocked:boolean;engaged:boolean;closed:boolean;revision:number;direct?:()=>boolean;restore?:()=>HTMLElement|null;terminals:Map<HTMLTextAreaElement,()=>boolean>}
export interface DisplayFocusLease {engage(event:Event):void;setBlocked(blocked:boolean):void;check():void;escape():void;activateDirect():void;directActivity():void;registerTerminal(element:HTMLTextAreaElement,current:()=>boolean):()=>void;close():void}
export const displayFocusKey:InjectionKey<DisplayFocus>=Symbol('display-focus');
/** Observes actual parent DOM focus. Author messages never grant engagement. */
export class DisplayFocus {
 readonly #entries=new Map<HTMLIFrameElement,Entry>();readonly #budget:FocusBudget;
 readonly #window:Window;#previous:HTMLElement|null;#disposed=false;#timer:number|null=null;
 constructor(readonly document:Document){
  this.#window=document.defaultView!;this.#budget=new FocusBudget(()=>this.#window.performance.now());
  this.#previous=document.activeElement instanceof HTMLElement?document.activeElement:null;
  document.addEventListener('focusin',this.#focus,true);document.addEventListener('visibilitychange',this.#visibility);
  this.#window.addEventListener('blur',this.#schedule);
 }
 #usable(element:HTMLElement|null):element is HTMLElement{return !!element?.isConnected&&element!==this.document.body&&!!element.getClientRects().length&&!element.matches(':disabled')&&!element.closest('[inert]');}
 #current(entry:Entry){return !this.#disposed&&!entry.closed&&entry.frame.isConnected&&this.#entries.get(entry.frame)===entry;}
 #enabled(entry:Entry){return this.#current(entry)&&!entry.blocked&&this.document.visibilityState==='visible';}
 #disengage(entry:Entry){entry.revision++;if(entry.engaged){entry.engaged=false;entry.changed(false);}}
 #focus=(event:FocusEvent)=>{
  const target=event.target;if(!(target instanceof HTMLElement))return;
  if(this.#entries.has(target as HTMLIFrameElement)){this.#schedule();return;}
  const owner=[...this.#entries.values()].find(entry=>(entry.restore?.()===target||(target instanceof HTMLTextAreaElement&&entry.terminals.get(target)?.()))&&this.#enabled(entry)&&entry.engaged);
  if(owner){for(const other of this.#entries.values())if(other!==owner)this.#disengage(other);return;}
  if(this.#usable(target))this.#previous=target;
  for(const entry of this.#entries.values())this.#disengage(entry);
 };
 #visibility=()=>{if(this.document.visibilityState!=='visible')for(const entry of this.#entries.values())this.#disengage(entry);};
 #schedule=()=>this.#arm(0);
 #arm(delay:number){if(this.#disposed||this.#timer!==null)return;this.#timer=this.#window.setTimeout(()=>{
  this.#timer=null;this.#check();
  // Crossing between child windows does not always focus the parent document.
  // One fallback timer exists only while a child window owns visible focus.
  if(this.#entries.size&&this.document.visibilityState==='visible'&&this.document.activeElement instanceof HTMLIFrameElement)this.#arm(250);
 },delay);}
 #check(){
  if(this.#disposed||this.document.visibilityState!=='visible')return;
  const active=this.document.activeElement,entry=this.#entries.get(active as HTMLIFrameElement);
  if(!entry){
   const owner=[...this.#entries.values()].find(candidate=>(candidate.restore?.()===active||(active instanceof HTMLTextAreaElement&&candidate.terminals.get(active)?.()))&&this.#enabled(candidate)&&candidate.engaged);
   if(owner){for(const other of this.#entries.values())if(other!==owner)this.#disengage(other);return;}
   if(active instanceof HTMLElement&&this.#usable(active))this.#previous=active;for(const other of this.#entries.values())this.#disengage(other);return;}
  if(!entry||!this.#current(entry)||entry.engaged&&!entry.blocked)return;
  // A delayed notification must not move focus after the user has already left this frame.
  const previous=this.#usable(this.#previous)?this.#previous:entry.head();
  if(this.#usable(previous)){if(previous instanceof HTMLIFrameElement)previous.contentWindow?.focus();else previous.focus({preventScroll:true});}
  if(!this.#current(entry))return;
  if(this.#budget.strike(entry.pane))for(const candidate of [...this.#entries.values()])if(this.#budget.blocked(candidate.pane))this.#fail(candidate);
 }
 #fail(entry:Entry){if(!this.#current(entry))return;this.#close(entry);entry.failed();}
 #close(entry:Entry){if(entry.closed)return;entry.closed=true;entry.revision++;entry.engaged=false;entry.terminals.clear();this.#entries.delete(entry.frame);if(!this.#entries.size&&this.#timer!==null){this.#window.clearTimeout(this.#timer);this.#timer=null;}entry.changed(false);}
 attach(pane:UUID,frame:HTMLIFrameElement,head:()=>HTMLElement|null,failed:()=>void,changed:(engaged:boolean)=>void,direct?:()=>boolean,restore?:()=>HTMLElement|null):DisplayFocusLease{
  const entry:Entry={pane,frame,head,failed,changed,blocked:false,engaged:false,closed:false,revision:0,direct,restore,terminals:new Map()};
  if(this.#disposed||this.#entries.size>=64||this.#entries.has(frame)){failed();return {engage(){},setBlocked(){},check(){},escape(){},activateDirect(){},directActivity(){},registerTerminal(){return ()=>{};},close(){}};}
  this.#entries.set(frame,entry);
  if(this.#budget.blocked(pane))this.#fail(entry);
  return {
   engage:event=>{
    if(!event.isTrusted||!this.#enabled(entry)||this.#budget.blocked(pane))return;
    const active=this.document.activeElement;if(active instanceof HTMLElement&&active!==frame&&this.#usable(active))this.#previous=active;
    for(const other of this.#entries.values())if(other!==entry)this.#disengage(other);
    entry.engaged=true;const revision=++entry.revision;entry.changed(true);
    // Let Vue remove the inert overlay first; retain the exact lifetime/gesture revision.
    queueMicrotask(()=>{if(this.#enabled(entry)&&entry.engaged&&revision===entry.revision)frame.focus({preventScroll:true});});
   },
   activateDirect:()=>{
    if(!entry.direct?.()||!this.#enabled(entry)||!this.document.hasFocus())return;
    const active=this.document.activeElement,root=frame.closest('[data-plugin-view]');
    if(active!==this.document.body && !(active instanceof HTMLElement&&(root?.contains(active)||active.matches('.tab-bar [role=tab][aria-selected=true]'))))return;
    for(const other of this.#entries.values())if(other!==entry)this.#disengage(other);
    entry.engaged=true;const revision=++entry.revision;entry.changed(true);
    queueMicrotask(()=>{if(this.#enabled(entry)&&entry.direct?.()&&entry.engaged&&revision===entry.revision)frame.focus({preventScroll:true});});
   },
   directActivity:()=>{
    if(!entry.direct?.()||!this.#enabled(entry)||!this.document.hasFocus()||this.document.activeElement!==frame||this.#window.navigator.userActivation?.isActive!==true)return;
    for(const other of this.#entries.values())if(other!==entry)this.#disengage(other);
    if(!entry.engaged){entry.engaged=true;entry.revision++;entry.changed(true);}
   },
   registerTerminal:(element,current)=>{
    if(!this.#current(entry)||entry.terminals.size>=4||!element.isConnected)return ()=>{};
    entry.terminals.set(element,current);return ()=>{entry.terminals.delete(element);this.#schedule();};
   },
   setBlocked:blocked=>{if(!this.#current(entry))return;entry.blocked=blocked;if(blocked)this.#disengage(entry);},
   check:this.#schedule,
   escape:()=>{
    if(!this.#enabled(entry)||!entry.engaged)return;
    const active=this.document.activeElement;
    if(active!==frame && !(active instanceof HTMLTextAreaElement && entry.terminals.get(active)?.()))return;
    this.#disengage(entry);const target=head();if(this.#usable(target))target.focus({preventScroll:true});
   },
   close:()=>this.#close(entry),
  };
 }
 dispose(){if(this.#disposed)return;this.#disposed=true;if(this.#timer!==null)this.#window.clearTimeout(this.#timer);this.#timer=null;
  this.document.removeEventListener('focusin',this.#focus,true);this.document.removeEventListener('visibilitychange',this.#visibility);this.#window.removeEventListener('blur',this.#schedule);
  for(const entry of [...this.#entries.values()])this.#close(entry);this.#previous=null;
 }
}
