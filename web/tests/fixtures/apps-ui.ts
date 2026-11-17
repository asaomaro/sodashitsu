// Isolated rendering contract: real Vue/DisplayClient/FrameHost, fake transport.
// This is not SDK/backend/grant end-to-end acceptance.
import {createApp,h,shallowRef} from 'vue';
import {DisplayClient,type DisplayTransport} from '../../src/display-client';
import {displayMetadata,displayOperation} from '../../src/displays';
import {DisplayFocus,displayFocusKey} from '../../src/display-focus';
import {primaryFace,viewFace} from '../../src/app-views';
import {placements,type Placement} from '../../src/apps';
import type {Pane,ViewBinding} from '../../src/protocol';
import AppPrimary from '../../src/components/AppPrimary.vue';
import AppViewHost from '../../src/components/AppViewHost.vue';
import {appCatalogFixture,appKeyFixture,I,V} from '../app-fixtures';
import {P,R,W,T,C} from '../fixtures';
import '../../src/style.css';
const revision=shallowRef(0),narrow=shallowRef(false),blocked=shallowRef(false),position=shallowRef<Placement>('right'),catalog=shallowRef(appCatalogFixture());
const reads:string[]=[],resources:string[]=[],closes:string[]=[],mutations:string[]=[];
let subscription=C,rows:ReturnType<typeof displayMetadata>[]=[],script=false;
const transport:DisplayTransport={phase:'ready',displayGeneration:1,
 async displaySubscribe(_p,_c,bound){subscription=crypto.randomUUID();bound?.(subscription);return subscription;},
 async displayFrame(_s,target,state,applied){resources.push(target.id+':'+state);applied?.(true);return true;},
 async displayContent(target){reads.push(rows.find(r=>r.id===target.id)!.name);return '<label>App input<input></label><button data-soda-action="increment">追加</button>';},
 async displayMutate(id,intent){mutations.push(intent.kind);return displayOperation({operation_id:id,status:'succeeded',effect:'enqueued',cleanup_incomplete:false,error:null,result:{enqueued:true}},'action');},
 async displayOperation(){throw Error('no operation');},
};
const manager=new DisplayClient(transport,()=>revision.value++),focus=new DisplayFocus(document);
const pane:Pane={id:P,label:null,content:{kind:'app',binding:{id:I,extension_key:appKeyFixture}}};
function binding():ViewBinding{return {id:V,extension_key:appKeyFixture,view_id:'details',target:'tab',pane_id:P,placement:position.value};}
createApp({setup:()=>()=>{void revision.value;return h('div',{class:'app-regions',style:'width:100%;height:640px'},[
 h('div',{class:'app-region-center'},[h(AppPrimary,{face:primaryFace(catalog.value,W,T,pane,manager.views,narrow.value,true),manager,blocked:blocked.value,onClose:()=>closes.push('app')})]),
 ...placements.map(p=>h('div',{class:'app-region','data-placement':p},p===position.value?[h(AppViewHost,{placement:p,face:viewFace(catalog.value,W,T,binding(),manager.views,true),manager,blocked:blocked.value,onClose:()=>closes.push('view')})]:[])),
 ]);}}).provide(displayFocusKey,focus).mount('#fixture');
manager.view([P],{panel:true,band:true,actions:true,script_html:true,collapse:true});
function publish(){manager.receive({event:'displays_changed',subscription,message_id:crypto.randomUUID(),epoch:C,displays:rows});}
function load(){rows=['sdk-app','sdk-mobile',V.replaceAll('-','')].map(name=>displayMetadata({pane_id:P,id:crypto.randomUUID(),version:crypto.randomUUID(),name,owner:{run_id:R,extension_id:'app-example',scope:'user'},kind:name===V.replaceAll('-','')&&position.value.startsWith('band-')?'band':'panel',format:script?'script-html':'html',title:name,size:name===V.replaceAll('-','')&&position.value.startsWith('band-')?80:320,collapsed:false,expires_at_ms:null}));publish();}
Object.assign(globalThis,{appsUI:{reads,resources,closes,mutations,load,narrow(value:boolean){narrow.value=value;},placement(value:Placement){position.value=value;load();},blocked(value:boolean){blocked.value=value;},inactive(){catalog.value={...catalog.value,instances:catalog.value.instances.map(i=>({...i,active:false,reason:'not_running_or_out_of_scope'}))};},script(){script=true;load();}}});
