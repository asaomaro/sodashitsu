import {appCatalogFixture} from '../tests/app-fixtures';
import {P,R,T,W} from '../tests/fixtures';
import {createPinia,setActivePinia} from 'pinia';
import {useSettingsStore} from '../adopted/packages/web/src/store/settings';
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {DisplayController} from '../adopted/packages/web/src/display/DisplayController';
import {useDisplayStore} from '../adopted/packages/web/src/store/display';
import type {NativeComposition} from './native-composition';
import {displayMetadata} from '../src/displays';
beforeEach(()=>vi.stubGlobal('window',{addEventListener:vi.fn()}));
afterEach(()=>vi.unstubAllGlobals());
const pane='11111111-1111-4111-8111-111111111111',id='22222222-2222-4222-8222-222222222222',version='33333333-3333-4333-8333-333333333333';
const metadata=displayMetadata({pane_id:pane,id,version,name:'sample',owner:{scope:'pane',run_id:'44444444-4444-4444-8444-444444444444'},kind:'panel',format:'text',title:null,size:200,collapsed:false,expires_at_ms:null});
it('keeps a visible face during subscription renewal and prunes it only after an actual empty metadata packet',()=>{
  setActivePinia(createPinia());const store=useDisplayStore();let changed=()=>{};
  const manager={metadataReady:true,views:[{metadata}],view:vi.fn(),reset:vi.fn(),operations:{views:[],resetSession:vi.fn()}};
  const composition={faceClient:manager,onFacesChanged:(f:()=>void)=>{changed=f;},apps:{catalog:{catalog:null}},client:{localManagementConnection:()=>()=>true,state:{snapshot:{workspaces:[{id:'w',tabs:[{id:'t',panes:[{id:pane,content:{kind:'terminal'}}],views:[]}] }]}}}} as unknown as NativeComposition;
  const c=new DisplayController({composition,store,active:()=>true,toast:vi.fn()});
  c.setPanes([pane]);changed();expect(store.infos.get(id)?.version).toBe(version);
  manager.metadataReady=false;manager.views=[];changed();expect(store.infos.has(id)).toBe(true);
  manager.metadataReady=true;changed();expect(store.infos.has(id)).toBe(false);
});

const tick=async()=>{for(let i=0;i<8;i++)await Promise.resolve();};
const policy=(enabled:boolean)=>({schema_version:1 as const,version,script_html_enabled:enabled});
function policyFixture(read:()=>Promise<ReturnType<typeof policy>>) {
  setActivePinia(createPinia());const store=useDisplayStore(),settings=useSettingsStore();let changed=()=>{},active=true;
  const operations={views:[] as any[],submit:vi.fn((_id:string,_intent:unknown)=>{}),resetSession:vi.fn()};
  const manager={metadataReady:true,views:[],view:vi.fn(),reset:vi.fn(),operations};
  const client={localManagementConnection:()=>()=>active,displayPreferences:read};
  const composition={faceClient:manager,onFacesChanged:(f:()=>void)=>{changed=f;},apps:{catalog:{catalog:null}},client} as unknown as NativeComposition;
  const controller=new DisplayController({composition,store,active:()=>active,toast:vi.fn()});
  return {controller,settings,operations,changed:()=>changed(),deactivate:()=>{active=false;}};
}
it('retains last observed policy after closing and ignores an older pending read',async()=>{
  let finish!:(value:ReturnType<typeof policy>)=>void;
  const pending=new Promise<ReturnType<typeof policy>>(resolve=>{finish=resolve;});let count=0;
  const f=policyFixture(()=>++count===1?Promise.resolve(policy(true)):pending);
  await f.controller.readPreferences(()=>true);expect(f.settings.displayScriptEnabled).toBe(true);
  const late=f.controller.readPreferences(()=>true);f.controller.retirePreferenceRead();
  finish(policy(false));await late;
  expect(f.settings.displayScriptEnabled).toBe(true);expect(f.controller.captureScript()).toBeNull();
});
it('reads canonical policy after an accepted write even after dialog close, but not after session retirement',async()=>{
  let count=0;const f=policyFixture(async()=>policy(++count>1));
  await f.controller.readPreferences(()=>true);const captured=f.controller.captureScript()!;
  let dialog=true;f.controller.setScript(true,captured,()=>dialog);
  expect(f.operations.submit).toHaveBeenCalledTimes(1);const id=f.operations.submit.mock.calls[0]![0];
  dialog=false;f.controller.retirePreferenceRead();
  f.operations.views=[{id,sending:false,reading:false,needsTracking:false,record:{status:'succeeded'}}];f.changed();await tick();
  expect(count).toBe(2);expect(f.settings.displayScriptEnabled).toBe(true);expect(f.operations.submit).toHaveBeenCalledTimes(1);
  await f.controller.readPreferences(()=>true);const next=f.controller.captureScript()!;
  f.controller.setScript(false,next,()=>true);const old=f.operations.submit.mock.calls[1]![0];
  f.controller.resetForMachineSwitch();f.operations.views=[{id:old,sending:false,reading:false,needsTracking:false,record:{status:'succeeded'}}];
  f.changed();await tick();expect(count).toBe(3);expect(f.settings.displayScriptEnabled).toBeNull();expect(f.operations.submit).toHaveBeenCalledTimes(2);
});

it('projects both current main variants and the tab view while marking mains as reserved',()=>{
 setActivePinia(createPinia());const store=useDisplayStore(),catalog=appCatalogFixture();let changed=()=>{};
 const app=catalog.instances.find(v=>v.kind==='main')!,binding=catalog.instances.find(v=>v.kind==='view')!;
 const row=(name:string)=>({metadata:displayMetadata({pane_id:P,id:crypto.randomUUID(),version:crypto.randomUUID(),name,owner:{scope:'user',extension_id:'app-example',run_id:R},kind:'panel',format:'text',title:name,size:200,collapsed:false,expires_at_ms:null})});
 const desktop=row(app.main!.display),mobile=row(app.main!.mobile_display!),view=row(binding.display_name!);
 const manager={metadataReady:true,views:[desktop,mobile,view],view:vi.fn(),reset:vi.fn(),operations:{views:[],resetSession:vi.fn()}};
 const doc={snapshot:{workspaces:[{id:W,tabs:[{id:T,panes:[{id:P,content:{kind:'app',binding:{id:app.instance_id,extension_key:app.extension_key}}}],views:[{id:binding.instance_id,extension_key:binding.extension_key,view_id:binding.view!.id,target:'tab',pane_id:P,placement:'right'}]}]}]}};
 const composition={faceClient:manager,onFacesChanged:(f:()=>void)=>{changed=f;},apps:{catalog:{catalog}},client:{localManagementConnection:()=>()=>true,state:doc}} as unknown as NativeComposition;
 const c=new DisplayController({composition,store,active:()=>true,toast:vi.fn()});c.setPanes([P]);changed();
 expect(store.infos.has(desktop.metadata.id)).toBe(true);expect(store.infos.has(mobile.metadata.id)).toBe(true);expect(store.infos.has(view.metadata.id)).toBe(true);
 expect([...store.mainFaceIds].sort()).toEqual([desktop.metadata.id,mobile.metadata.id].sort());expect(store.mainFaceIds.has(view.metadata.id)).toBe(false);
});

it('pauses display receipts on a realm switch and clears them only on root session retirement',async()=>{
 let count=0;const f=policyFixture(async()=>policy(++count>1));
 await f.controller.readPreferences(()=>true);f.controller.setScript(true,f.controller.captureScript()!,()=>true);
 const operation=f.operations.submit.mock.calls[0]![0];
 f.controller.resetForMachineSwitch();expect(f.operations.resetSession).not.toHaveBeenCalled();
 f.operations.views=[{id:operation,sending:false,reading:false,needsTracking:false,record:{status:'succeeded'}}];
 f.deactivate();f.changed();await tick();expect(count).toBe(1);
 f.controller.resetForSession();expect(f.operations.resetSession).toHaveBeenCalledTimes(1);
});

it('does not reopen the root display subscription while the selected realm is remote',()=>{
 setActivePinia(createPinia());const store=useDisplayStore(),operations={views:[],resetSession:vi.fn()};
 const manager={metadataReady:false,views:[],view:vi.fn(),reset:vi.fn(),operations};
 let local=false;
 const composition={faceClient:manager,onFacesChanged:()=>{},client:{localManagementConnection:()=>()=>local}} as unknown as NativeComposition;
 const controller=new DisplayController({composition,store,active:()=>true,toast:vi.fn()});
 controller.setPanes([P]);controller.onOpened();expect(manager.view).not.toHaveBeenCalled();
 local=true;controller.setPanes([P]);expect(manager.view).toHaveBeenCalledTimes(1);
});
