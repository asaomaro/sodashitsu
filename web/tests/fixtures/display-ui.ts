// Contract fixture: real Vue/FrameHost/DisplayClient, explicitly fake transport.
// Native public pages are exercised, but this is not backend authorization acceptance.
import { createApp, Fragment, h, shallowRef, ref, nextTick } from 'vue';
import { header, nativeRow } from '../fixtures';
import type { ResizeObservation } from '../../src/resize';
import { DisplayFocus,displayFocusKey } from '../../src/display-focus';
import DisplaySettings from '../../src/components/DisplaySettings.vue';
import type { Phase } from '../../src/client';
import PaneView from '../../src/components/PaneView.vue';
import { DisplayClient, type DisplayTransport } from '../../src/display-client';
import { LayoutPreferenceStore } from '../../src/display-layout-preferences';
import { displayMetadata, displayOperation, type DisplayIntent, type DisplayPreferences, type DisplayOperation } from '../../src/displays';
import type { UUID,Pane } from '../../src/protocol';
import '../../src/style.css';
import '@xterm/xterm/css/xterm.css';
const P='11111111-1111-4111-8111-111111111111',R='33333333-3333-4333-8333-333333333333';
const rows=shallowRef<ReturnType<typeof displayMetadata>[]>([]),revision=shallowRef(0),blocked=shallowRef(false);
const mutations:{id:UUID;intent:DisplayIntent}[]=[],resources:string[]=[],reads:string[]=[];
const focus=new DisplayFocus(document),settingsOpen=shallowRef(false),phase=shallowRef<Phase>('ready');
let preferences:DisplayPreferences={schema_version:1,version:crypto.randomUUID(),script_html_enabled:false};
const preferenceReads:{cancelled:boolean}[]=[],operationReads:string[]=[],readGates:(()=>void)[]=[],sendGates:(()=>void)[]=[],journal=new Map<UUID,DisplayOperation>();
let holdRead=false,holdSend=false,pendingResults=false,outcome:'normal'|'lost'|'uncertain'|'rejected'|'unknown'='normal';
const settingsClient={get displayGeneration(){return transport.displayGeneration;},async displayPreferences(cancelled?:Promise<void>){
 const value=structuredClone(preferences),entry={cancelled:false,version:value.version};preferenceReads.push(entry);void cancelled?.then(()=>{entry.cancelled=true;});
 if(holdRead){holdRead=false;await new Promise<void>(resolve=>readGates.push(resolve));}return value;
}};
const boundary={keys:0,paste:0,wheel:0};document.body.addEventListener('keydown',()=>boundary.keys++);document.body.addEventListener('paste',()=>boundary.paste++);document.body.addEventListener('wheel',()=>boundary.wheel++);
let subscription=crypto.randomUUID(),body='<form data-soda-action="save"><label>Title<input name="title" value="before"></label><button>保存</button></form>',fail=false;
const transport:DisplayTransport={phase:'ready',displayGeneration:1,
 async displaySubscribe(_panes,_caps,bound){subscription=crypto.randomUUID();bound?.(subscription);return subscription;},
 async displayFrame(_s,target,state,applied){resources.push(target.id+':'+state);applied?.(true);return true;},
 async displayContent(target){reads.push(target.id);if(fail){fail=false;throw Error('fixture read error');}return body;},
 async displayMutate(id,intent){
  mutations.push({id,intent});
  if(intent.kind==='settings'){
   if(outcome!=='rejected')preferences={schema_version:1,version:crypto.randomUUID(),script_html_enabled:intent.script_html_enabled};
   const effect=outcome==='rejected'?'none':outcome==='unknown'?'unknown':'applied',uncertain=outcome==='uncertain'||outcome==='unknown';
   const record=displayOperation({operation_id:id,status:outcome==='rejected'?'rejected':uncertain?'uncertain':'succeeded',effect,cleanup_incomplete:uncertain,error:outcome==='rejected'?'conflict':uncertain?'persistence_failed':null,result:{preferences:structuredClone(preferences),changed:effect==='applied'}},'settings');journal.set(id,record);
   if(holdSend){holdSend=false;await new Promise<void>(resolve=>sendGates.push(resolve));}if(outcome==='lost')throw Error('fixture response loss');return record;
  }
  return displayOperation({operation_id:id,status:'succeeded',effect:intent.kind==='action'?'enqueued':'applied',cleanup_incomplete:false,error:null,result:intent.kind==='action'?{enqueued:true}:{closed:true}},intent.kind);
 },
 async displayOperation(id,kind){operationReads.push(id);if(pendingResults)return displayOperation({operation_id:id,status:'uncertain',effect:'unknown',cleanup_incomplete:false,error:null,result:null},kind);const value=journal.get(id);if(!value)throw Error('unknown fixture operation');return displayOperation(value,kind);},
};
const layoutPreferences=new LayoutPreferenceStore(null),layoutRevision=shallowRef(0);layoutPreferences.subscribe(()=>layoutRevision.value++);
const paneView=ref<InstanceType<typeof PaneView>>(),resizeObservations:ResizeObservation[]=[],inputs:number[][]=[];
const manager=new DisplayClient(transport,()=>{revision.value++;});
const pane=shallowRef<Pane>({id:P,label:'端末',content:{kind:'terminal',shell:'/bin/sh',cwd:'/fixture'}}),status={pane_id:P,run_id:R,status:'running' as const,pid:1,exit:null,terminal:null,error:null};
createApp({setup:()=>()=>{void revision.value;return h(Fragment,null,[h(PaneView,{ref:paneView,pane:pane.value,status,onInput:(_pane:UUID,bytes:Uint8Array)=>inputs.push([...bytes]),onResize:(_pane:UUID,_run:UUID,observation:ResizeObservation)=>resizeObservations.push(observation),active:true,blocked:blocked.value||settingsOpen.value,displays:manager.views,displayManager:manager,displayOperations:manager.operations.views,layoutPreferences,layoutRevision:layoutRevision.value}),h(DisplaySettings,{client:settingsClient,phase:phase.value,open:settingsOpen.value,owner:manager.operations,operations:manager.operations.views,layoutPreferences,layoutRevision:layoutRevision.value,onClose:()=>{settingsOpen.value=false;}})]);}}).provide(displayFocusKey,focus).mount('#fixture');
const opener=document.createElement('button');opener.id='settings-opener';opener.textContent='表示設定';opener.style.cssText='position:fixed;bottom:8px;right:8px';opener.onclick=()=>{settingsOpen.value=true;};document.body.append(opener);
manager.view([P],{panel:true,band:true,actions:true,script_html:true,collapse:true});
function publish(){manager.receive({event:'displays_changed',subscription,message_id:crypto.randomUUID(),epoch:crypto.randomUUID(),displays:rows.value});}
Object.assign(globalThis,{ui:{mutations,resources,reads,manager,preferenceReads,operationReads,boundary,resizeObservations,inputs,
 async paint(extendedKeys=false){await nextTick();const h=header();h.pane_id=P;h.run_id=R;if(extendedKeys){h.input.disambiguate_escape_codes=true;h.input.report_event_types=true;h.input.report_all_keys_as_escape=true;}return paneView.value!.apply({header:h,rows:new Map([['normal',nativeRow('normal')],['alternate',nativeRow('alternate')]]),exit:null,error:null,reset:true},()=>true);},
 app(){pane.value={id:P,label:'表示用アプリ',content:{kind:'app',binding:{id:crypto.randomUUID(),extension_key:'opaque:fixture'}}};},
 advanceEpoch(){Object.assign(transport,{displayGeneration:transport.displayGeneration+1});},pendingResults(){pendingResults=true;},holdRead(){holdRead=true;},releaseRead(){for(const resolve of readGates.splice(0))resolve();},
 holdSend(){holdSend=true;},releaseSend(){for(const resolve of sendGates.splice(0))resolve();},
 outcome(value:typeof outcome){outcome=value;},preferences(value:boolean){preferences={schema_version:1,version:crypto.randomUUID(),script_html_enabled:value};},
 phase(value:Phase){phase.value=value;Object.assign(transport,{phase:value,displayGeneration:transport.displayGeneration+1});if(value==='ready')manager.view([P],{panel:true,band:true,actions:true,script_html:true,collapse:true});else manager.reset();},
 add(kind='panel',collapsed=false,format='html'){const entry=displayMetadata({pane_id:P,id:crypto.randomUUID(),version:crypto.randomUUID(),name:`fixture${rows.value.length}`,owner:{run_id:R,extension_id:'contract-fixture',scope:'user'},kind,format,title:kind==='band'?'進捗':'作業パネル',size:kind==='band'?80:320,collapsed,expires_at_ms:null});rows.value=[...rows.value,entry];publish();return entry.id;},
 update(value='<p>Updated body</p>'){body=value;rows.value=rows.value.map(row=>({...row,version:crypto.randomUUID()}));publish();},
 body(value:string){body=value;},remove(){rows.value=[];publish();},refresh(){publish();},block(value:boolean){blocked.value=value;},fail(){fail=true;},
}});
