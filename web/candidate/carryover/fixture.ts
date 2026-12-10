import { createApp, h, nextTick } from 'vue';
import { createPinia, setActivePinia } from 'pinia';
import WorkspaceView from '../../adopted/packages/web/src/components/WorkspaceView.vue';
import ConversationWindow from '../../adopted/packages/web/src/components/ConversationWindow.vue';
import { ConnectionKey, TerminalRegistryKey } from '../../adopted/packages/web/src/injection';
import { useWorkspaceToolsStore } from '../../adopted/packages/web/src/store/workspaceTools';
import { useConversationWindowStore } from '../../adopted/packages/web/src/store/conversationWindow';
import { useViewStore } from '../../adopted/packages/web/src/store/view';
import { createDockDrag } from '../../adopted/packages/web/src/display/dockDrag';

const pinia = createPinia(); setActivePinia(pinia);
const tools = useWorkspaceToolsStore().forRealm({kind:'local'}); const conversation = useConversationWindowStore(); const view = useViewStore();
const selectionKey = JSON.stringify(['tab', undefined]);
tools.forTab(selectionKey);
const selection = tools.forTab(selectionKey);
const requests: {operation:string;path?:string;content?:string}[] = [];
let failRead = false;
let finishWrite: ((value: {version:string})=>void) | undefined;
const conn = { request(_method:string, p:{operation:string;path?:string;content?:string}) {
  requests.push(p);
  if (p.operation === 'read') return failRead ? Promise.reject(new Error('read failed')) : Promise.resolve({text:'original',version:'v1'});
  if (p.operation === 'write') return new Promise(resolve => { finishWrite = resolve; });
  return Promise.resolve({entries:[]});
}};
const focusCalls:string[]=[];
const app = createApp({render:()=>h('div',[h(WorkspaceView,{workspaceId:'ws',tabId:'tab',kind:'file'}),h(ConversationWindow)])});
app.use(pinia); app.provide(ConnectionKey,conn as never); app.provide(TerminalRegistryKey,{get:()=>undefined,focus:(id:string)=>focusCalls.push(id)} as never); app.mount('#app');
window.confirm = () => true;
const events:string[]=[]; const terminal=document.querySelector<HTMLInputElement>('#terminal')!;
for(const event of ['keydown','keyup','paste']) terminal.addEventListener(event, e=>events.push(`${event}:${(e as KeyboardEvent).key ?? ''}`));
const drag=createDockDrag({id:'display',paneId:'pane',box:()=>({left:0,top:0,width:500,height:500}),float:()=>false,setState:()=>{},drop:()=>{}});
const grip=document.createElement('div');document.body.append(grip);
function pointer(type:string) { return new PointerEvent(type,{button:0,pointerId:1,bubbles:true,clientX:30,clientY:30}); }
Object.assign(window,{fixture:{
 async ready(){await nextTick(); await nextTick();},
 async select(path:string){selection.path=path;await nextTick();await nextTick();},
 failRead(value:boolean){failRead=value;},
 requests(){return requests.map(x=>({...x}));},
 drafts(){return JSON.parse(JSON.stringify(tools.drafts));},
 selection(){return selection.path;},
 finishWrite(){finishWrite?.({version:'v2'});},
 startDrag(){terminal.focus();drag.onPointerDown(pointer('pointerdown'));},
 endDrag(){drag.onPointerUp(pointer('pointerup'));},
 key(type:string,key:string){terminal.dispatchEvent(new KeyboardEvent(type,{key,code:key==='Escape'?'Escape':`Key${key.toUpperCase()}`,bubbles:true,cancelable:true}));},
 paste(){terminal.dispatchEvent(new ClipboardEvent('paste',{bubbles:true,cancelable:true}));},
 events(){return [...events];},
 async focusRace(){conversation.open('pane','summary');await nextTick();(document.querySelector('#elsewhere') as HTMLElement).focus();await nextTick();return document.activeElement?.id;},
 async openFromElsewhere(){view.focusedPaneId='pane';(document.querySelector('#elsewhere') as HTMLElement).focus();conversation.open('pane','summary');await nextTick();await nextTick();},
 selectPane(id:string){view.focusedPaneId=id;},
 focusCalls(){return [...focusCalls];},
}});
