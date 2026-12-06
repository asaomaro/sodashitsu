import { createPinia, setActivePinia } from 'pinia';
import { beforeEach, describe, expect, it } from 'vitest';
import { useMachinesStore } from '../adopted/packages/web/src/store/machines';
import { useNormalMachinesStore } from '../adopted/packages/web/src/store/normalMachines';
import { machinePacket, type MachinePacket } from '../src/machine-model';

const id=(n:number)=>`70000000-7000-4000-8000-${String(n).padStart(12,'0')}`;
const row={id:id(3),label:'remote',target:'host',remote_state_dir:'/tmp/soda',enabled:true,profile_generation:id(4),status:'online',connection_id:id(5),peer_instance_id:id(6),error:null,last_response_ms:null};
const catalog=(runtime=id(1),r:Record<string,unknown>=row)=>({event:'machines_changed',kind:'catalog',catalog:{runtime_id:runtime,revision:id(2),machines:[r]}});
const summary=(r:Record<string,unknown>=row)=>({event:'machines_changed',kind:'summary',machine_id:r.id,profile_generation:r.profile_generation,connection_id:r.connection_id,peer_instance_id:r.peer_instance_id,summary:{version:1,workspaces:[{workspace_id:id(9),label:'real workspace',label_truncated:false,tab_count:3,pane_count:5}],truncated:false}});
const packet=(v:unknown):MachinePacket=>machinePacket(v,JSON.stringify(v))!;

describe('native machine overview',()=>{
 beforeEach(()=>setActivePinia(createPinia()));
 it('requires a matching real summary, and exposes only native workspace facts',()=>{
  const s=useMachinesStore();s.observeNative(packet(catalog()));
  expect(s.statusOf(id(3))?.state).toBe('online');expect(s.isSelectable(id(3))).toBe(false);
  s.observeNative(packet(summary()));expect(s.isSelectable(id(3))).toBe(true);
  expect(s.nativeRows[id(3)]?.workspaces).toEqual([{workspace_id:id(9),label:'real workspace',label_truncated:false,tab_count:3,pane_count:5}]);
  expect(s.summaries[id(3)]).toBeUndefined();expect(s.agentsInWorkspace(id(3),id(9))).toEqual([]);
 });
 it('rejects stale physical/profile/peer summaries, clears on runtime or profile change, and requires a fresh summary after monitor loss',()=>{
  const s=useMachinesStore();s.observeNative(packet(catalog()));s.observeNative(packet(summary()));
  const changed={...row,connection_id:id(7)};
  s.observeNative(packet(catalog(id(1),changed)));
  expect(s.nativeRows[id(3)]).toBeUndefined();s.observeNative(packet(summary()));expect(s.isSelectable(id(3))).toBe(false);
  s.observeNative(packet(summary(changed)));expect(s.isSelectable(id(3))).toBe(true);
  s.observeNative(packet({event:'machines_changed',kind:'catalog',catalog:null}));
  expect(s.isSelectable(id(3))).toBe(false);expect(s.statusOf(id(3))?.state).toBe('reconnecting');
  s.observeNative(packet(catalog(id(1),changed)));expect(s.isSelectable(id(3))).toBe(false);
  s.observeNative(packet(summary(changed)));expect(s.isSelectable(id(3))).toBe(true);
  s.observeNative(packet(catalog(id(8),changed)));expect(s.nativeRows[id(3)]).toBeUndefined();
  s.observeNative(packet(summary({...changed,profile_generation:id(10)})));expect(s.isSelectable(id(3))).toBe(false);
  s.observeNative(packet(summary({...changed,peer_instance_id:id(11)})));expect(s.isSelectable(id(3))).toBe(false);
 });
 it('filters disabled machines, reflects non-online status, and clears on root logout',()=>{
  const s=useMachinesStore();s.observeNative(packet(catalog()));s.observeNative(packet(summary()));
  s.observeNative(packet(catalog(id(1),{...row,status:'backoff',connection_id:null,peer_instance_id:null,error:'connection_unavailable'})));
  expect(s.statusOf(id(3))?.state).toBe('reconnecting');expect(s.isSelectable(id(3))).toBe(false);
  s.observeNative(packet(catalog(id(1),{...row,enabled:false,status:'disabled',connection_id:null,peer_instance_id:null})));
  expect(s.machines).toEqual([]);expect(s.nativeRows[id(3)]).toBeUndefined();
  s.clearNative();expect(s.nativeMode).toBe(false);expect(s.nativeCatalog).toBeNull();
 });
 it('preserves full summary filtering through the normal wrapper',()=>{
  const raw=useMachinesStore(),s=useNormalMachinesStore();
  raw.summaries[id(3)]={connected:true,everConnected:true,workspaces:[{id:id(9),label:'both',cwd:'/',tabIds:[id(10),id(11)],activeTabId:id(10),groupId:null,git:null,autoLabel:false,assistant:{paneId:id(12)}}],tabWorkspace:{[id(10)]:id(9),[id(11)]:id(9)},panes:{[id(12)]:{tabId:id(10),agent:null,label:null,title:null},[id(13)]:{tabId:id(11),agent:null,label:null,title:null}}} as unknown as (typeof raw.summaries)[string];
  expect(Object.keys(s.summaries[id(3)]!.panes)).toEqual([id(13)]);
  expect(s.summaries[id(3)]!.workspaces[0]!.activeTabId).toBe(id(11));
  expect(raw.summaries[id(3)]!.panes[id(12)]).toBeDefined();
 });
});
