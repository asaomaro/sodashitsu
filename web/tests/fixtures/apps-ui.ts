// Isolated rendering contract: real Vue/DisplayClient/FrameHost, fake transport.
// This is not SDK/backend/grant end-to-end acceptance.
import {createApp,h,shallowRef} from 'vue';
import {DisplayClient,type DisplayTransport} from '../../src/display-client';
import {LayoutPreferenceStore} from '../../src/display-layout-preferences';
import {displayMetadata,displayOperation} from '../../src/displays';
import {DisplayFocus,displayFocusKey} from '../../src/display-focus';
import {primaryFace,viewFace} from '../../src/app-views';
import {placements,type Placement} from '../../src/apps';
import type {Pane,ViewBinding} from '../../src/protocol';
import PaneView from '../../src/components/PaneView.vue';
import AppManager from '../../src/components/AppManager.vue';
import {AppClient} from '../../src/app-client';
import {AppOperations} from '../../src/app-operations';
import {rawAppOperationFixture,publicOperationsFixture} from '../app-fixtures';
import type {AppIntent} from '../../src/apps';
import AppPrimary from '../../src/components/AppPrimary.vue';
import AppViewHost from '../../src/components/AppViewHost.vue';
import {appCatalogFixture,appKeyFixture,I,V} from '../app-fixtures';
import {P,R,W,T,C} from '../fixtures';
import '../../src/style.css';
const composition=shallowRef(!!(globalThis as any).appFixtureComposition),managerOpen=shallowRef(false),appRevision=shallowRef(0),appOperations=shallowRef<ReturnType<AppOperations['get']>[]>([]);
const boundary={keys:0,paste:0,wheel:0};document.body.addEventListener('keydown',()=>boundary.keys++);document.body.addEventListener('paste',()=>boundary.paste++);document.body.addEventListener('wheel',()=>boundary.wheel++);
const submitted:{id:string;intent:AppIntent}[]=[],publicReads:string[]=[];let rejectConfig=false,holdPublic=false,releasePublic:(()=>void)|null=null;
const appTransport={phase:'ready' as const,appGeneration:1,async appCatalog(){return catalog.value;},async appMutate(id:string,intent:AppIntent){submitted.push({id,intent});return {...rawAppOperationFixture(intent.kind==='config'?'config':'call',id),...(rejectConfig&&intent.kind==='config'?{status:'rejected',effect:'none',delivery:'not_sent',error:'conflict'}:{})} as any;},async appOperation(id:string,domain:'config'|'call'){return rawAppOperationFixture(domain,id) as any;},async appPublicOperations(_key:string,instance:string,cancelled?:Promise<void>){publicReads.push(instance);if(holdPublic)await new Promise<void>(resolve=>{releasePublic=resolve;});return publicOperationsFixture();}};
const appOwner=new AppOperations(appTransport,()=>{appOperations.value=[...appOwner.views];}),catalogOwner=new AppClient(appTransport,()=>{appRevision.value++;});appOwner.setConnected(true);
const revision=shallowRef(0),narrow=shallowRef(false),blocked=shallowRef(false),position=shallowRef<Placement>('right'),catalog=shallowRef(appCatalogFixture());
const reads:string[]=[],resources:string[]=[],closes:string[]=[],mutations:string[]=[];
let subscription=C,rows:ReturnType<typeof displayMetadata>[]=[],script=false;
const transport:DisplayTransport={phase:'ready',displayGeneration:1,
 async displaySubscribe(_p,_c,bound){subscription=crypto.randomUUID();bound?.(subscription);if(composition.value)queueMicrotask(load);return subscription;},
 async displayFrame(_s,target,state,applied){resources.push(target.id+':'+state);applied?.(true);return true;},
 async displayContent(target){reads.push(rows.find(r=>r.id===target.id)!.name);return '<label>App input<input></label><button data-soda-action="increment">追加</button>';},
 async displayMutate(id,intent){mutations.push(intent.kind);return displayOperation({operation_id:id,status:'succeeded',effect:'enqueued',cleanup_incomplete:false,error:null,result:{enqueued:true}},'action');},
 async displayOperation(){throw Error('no operation');},
};
const layoutPreferences=new LayoutPreferenceStore(null),layoutRevision=shallowRef(0);layoutPreferences.subscribe(()=>layoutRevision.value++);
const manager=new DisplayClient(transport,()=>revision.value++),focus=new DisplayFocus(document);
const pane:Pane={id:P,label:null,content:{kind:'app',binding:{id:I,extension_key:appKeyFixture}}};
function binding():ViewBinding{return {id:V,extension_key:appKeyFixture,view_id:'details',target:'tab',pane_id:P,placement:position.value};}
createApp({setup:()=>()=>{void revision.value;void appRevision.value;return h('div',{class:'app-regions',style:'width:100%;height:640px'},[
 h('div',{class:'app-region-center'},[composition.value?h(PaneView,{pane,status:null,active:true,blocked:blocked.value,appCatalog:catalog.value,workspaceId:W,tabId:T,appViews:[{...binding(),target:'pane'}],displays:manager.views,displayManager:manager,layoutPreferences,layoutRevision:layoutRevision.value,onCloseApp:()=>closes.push('app'),onCloseView:()=>closes.push('view')}):h(AppPrimary,{face:primaryFace(catalog.value,W,T,pane,manager.views,narrow.value,true),manager,blocked:blocked.value,onClose:()=>closes.push('app')})]),
 h(AppManager,{open:managerOpen.value,phase:appTransport.phase,revision:appRevision.value,client:appTransport,catalogOwner,owner:appOwner,operations:appOperations.value.filter((op):op is NonNullable<typeof op>=>!!op),workspace:{id:W,label:'Fixture workspace',cwd:'/fixture',project_dir:null,group_id:null,active_tab_id:T,tabs:[{id:T,label:'Fixture tab',focused_pane_id:P,zoomed_pane_id:null,panes:[pane],views:[binding()],layout:{kind:'pane',pane_id:P}}]},tabId:T,paneId:P,onClose:()=>{managerOpen.value=false;}}),
 ...placements.map(p=>h('div',{class:'app-region','data-placement':p},!composition.value&&p===position.value?[h(AppViewHost,{placement:p,face:viewFace(catalog.value,W,T,binding(),manager.views,true),manager,blocked:blocked.value,onClose:()=>closes.push('view')})]:[])),
 ]);}}).provide(displayFocusKey,focus).mount('#fixture');
const appOpener=document.createElement('button');appOpener.id='apps-opener';appOpener.textContent='アプリ/ビュー';appOpener.onclick=()=>{catalogOwner.view(W,true);managerOpen.value=true;};document.body.prepend(appOpener);
manager.view([P],{panel:true,band:true,actions:true,script_html:true,collapse:true});
function publish(){manager.receive({event:'displays_changed',subscription,message_id:crypto.randomUUID(),epoch:C,displays:rows});}
function load(){rows=['sdk-app','sdk-mobile',V.replaceAll('-','')].map(name=>displayMetadata({pane_id:P,id:crypto.randomUUID(),version:crypto.randomUUID(),name,owner:{run_id:R,extension_id:'app-example',scope:'user'},kind:name===V.replaceAll('-','')&&position.value.startsWith('band-')?'band':'panel',format:script?'script-html':'html',title:name,size:name===V.replaceAll('-','')&&position.value.startsWith('band-')?80:320,collapsed:false,expires_at_ms:null}));publish();}
Object.assign(globalThis,{appsUI:{rejectConfig(){rejectConfig=true;},composition(){composition.value=true;},boundary,submitted,publicReads,holdPublic(){holdPublic=true;},releasePublic(){releasePublic?.();},advanceEpoch(){appTransport.appGeneration++;appRevision.value++;},sourceChange(){catalog.value={...catalog.value,source_revision:catalog.value.source_revision+1};catalogOwner.refresh();},reads,resources,closes,mutations,load,narrow(value:boolean){narrow.value=value;},placement(value:Placement){position.value=value;load();},blocked(value:boolean){blocked.value=value;},inactive(){catalog.value={...catalog.value,instances:catalog.value.instances.map(i=>({...i,active:false,reason:'not_running_or_out_of_scope'}))};},script(){script=true;load();}}});
