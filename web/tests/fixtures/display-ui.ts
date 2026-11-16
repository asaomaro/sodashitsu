// Contract fixture: real Vue/FrameHost/DisplayClient, explicitly fake transport.
// Native public pages are exercised, but this is not backend authorization acceptance.
import { createApp, h, shallowRef } from 'vue';
import { DisplayFocus,displayFocusKey } from '../../src/display-focus';
import PaneView from '../../src/components/PaneView.vue';
import { DisplayClient, type DisplayTransport } from '../../src/display-client';
import { displayMetadata, displayOperation, type DisplayIntent } from '../../src/displays';
import type { UUID } from '../../src/protocol';
import '../../src/style.css';
import '@xterm/xterm/css/xterm.css';
const P='11111111-1111-4111-8111-111111111111',R='33333333-3333-4333-8333-333333333333';
const rows=shallowRef<ReturnType<typeof displayMetadata>[]>([]),revision=shallowRef(0),blocked=shallowRef(false);
const mutations:{id:UUID;intent:DisplayIntent}[]=[],resources:string[]=[],reads:string[]=[];
const focus=new DisplayFocus(document);
let subscription=crypto.randomUUID(),body='<form data-soda-action="save"><label>Title<input name="title" value="before"></label><button>保存</button></form>',fail=false;
const transport:DisplayTransport={phase:'ready',displayGeneration:1,
 async displaySubscribe(_panes,_caps,bound){subscription=crypto.randomUUID();bound?.(subscription);return subscription;},
 async displayFrame(_s,target,state,applied){resources.push(target.id+':'+state);applied?.(true);return true;},
 async displayContent(target){reads.push(target.id);if(fail){fail=false;throw Error('fixture read error');}return body;},
 async displayMutate(id,intent){mutations.push({id,intent});return displayOperation({operation_id:id,status:'succeeded',effect:intent.kind==='action'?'enqueued':'applied',cleanup_incomplete:false,error:null,result:intent.kind==='action'?{enqueued:true}:{closed:true}},intent.kind);},
 async displayOperation(){throw Error('unexpected read');},
};
const manager=new DisplayClient(transport,()=>{revision.value++;});
const pane={id:P,label:'端末',shell:'/bin/sh',cwd:'/fixture'},status={pane_id:P,run_id:R,status:'running' as const,pid:1,exit:null,terminal:null,error:null};
createApp({setup:()=>()=>{void revision.value;return h(PaneView,{pane,status,active:true,blocked:blocked.value,displays:manager.views,displayManager:manager,displayOperations:manager.operations.views});}}).provide(displayFocusKey,focus).mount('#fixture');
manager.view([P],{panel:true,band:true,actions:true,script_html:true,collapse:true});
function publish(){manager.receive({event:'displays_changed',subscription,message_id:crypto.randomUUID(),epoch:crypto.randomUUID(),displays:rows.value});}
Object.assign(globalThis,{ui:{mutations,resources,reads,manager,
 add(kind='panel',collapsed=false,format='html'){const entry=displayMetadata({pane_id:P,id:crypto.randomUUID(),version:crypto.randomUUID(),name:'fixture',owner:{run_id:R,extension_id:'contract-fixture',scope:'user'},kind,format,title:kind==='band'?'進捗':'作業パネル',size:kind==='band'?80:320,collapsed,expires_at_ms:null});rows.value=[...rows.value,entry];publish();return entry.id;},
 update(){body='<p>Updated body</p>';rows.value=rows.value.map(row=>({...row,version:crypto.randomUUID()}));publish();},
 body(value:string){body=value;},remove(){rows.value=[];publish();},refresh(){publish();},block(value:boolean){blocked.value=value;},fail(){fail=true;},
}});
