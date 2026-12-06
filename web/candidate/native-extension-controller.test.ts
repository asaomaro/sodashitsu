import { expect, it, vi } from 'vitest';
import { ExtensionController } from '../adopted/packages/web/src/extensions/ExtensionController';
import { OperationError, type Client } from '../src/client';
import { createPinia } from 'pinia';
import { useExtensionsStore as makeStore } from '../adopted/packages/web/src/store/extensions';
import type { useExtensionsStore } from '../adopted/packages/web/src/store/extensions';

it('settles an accepted operation after the dialog owner changes, without replaying the write', async () => {
  const busy = new Set<string>();
  const store = { list:null, approvalHistory:null, busy, operationUnknown:new Map(),
    setBusy:(key:string,on:boolean)=>{if(on)busy.add(key);else busy.delete(key);},
    setUnknown:vi.fn(), setResult:vi.fn(), setLoadFailed:vi.fn(), setList:vi.fn(), clear:vi.fn() };
  let finish!:(value:unknown)=>void;
  const operation = new Promise(resolve=>{finish=resolve;});
  const record = {operation_id:'id',key:'project:item',digest:'a'.repeat(64),change:{kind:'approve'},status:'succeeded',write_id:'write',changed:true,error:null,effect:'replaced',cleanup_incomplete:false};
  const write = vi.fn(async (_id:string,_target:unknown,_intent:unknown,before:()=>boolean,sent:()=>void)=>{
    expect(before()).toBe(true);sent();return {...record,status:'running',changed:null,effect:'unknown'};
  });
  const client = {localManagementConnection:()=>()=>true,extensions:()=>new Promise(()=>{}),changeExtension:write,extensionOperation:()=>operation} as unknown as Client;
  const controller = new ExtensionController({client,store:store as unknown as ReturnType<typeof useExtensionsStore>,toast:vi.fn()});
  controller.onOpened(); let visible = true;
  const result = controller.approve('project:item','a'.repeat(64),()=>visible);
  await vi.waitFor(()=>expect(write).toHaveBeenCalledOnce());visible=false;
  finish({...record,operation_id:write.mock.calls[0]![0]});
  expect(await result).toBe('done');expect(write).toHaveBeenCalledOnce();expect(busy.has('project:item')).toBe(false);
  controller.resetForSession();
});

it('keeps the terminal effect and cleanup facts until the session is retired', async () => {
  const store = makeStore(createPinia()), toast = vi.fn();
  const change = vi.fn(async (id:string,_target:unknown,intent:unknown,_current:()=>boolean,sent:()=>void) => {
    sent(); return {operation_id:id,write_id:'write',key:'project:item',digest:'a'.repeat(64),change:intent,
      status:'failed',changed:null,error:'persistence_failed',effect:'unknown',cleanup_incomplete:true};
  });
  const client = {localManagementConnection:()=>()=>true,extensions:()=>new Promise(()=>{}),changeExtension:change} as unknown as Client;
  const controller = new ExtensionController({client,store,toast});controller.onOpened();
  expect(await controller.approve('project:item','a'.repeat(64))).toBe('failed');
  const saved = [...store.operationResults.values()][0]!;
  expect(saved).toMatchObject({status:'failed',effect:'unknown',cleanup_incomplete:true,error:'persistence_failed'});
  expect(toast).toHaveBeenCalled();controller.onClosed();
  expect([...store.operationResults.values()]).toEqual([saved]);
  controller.resetForSession();expect(store.operationResults.size).toBe(0);
});

it('reports a lost reload as unknown without repeating it', async () => {
  const store = makeStore(createPinia()), toast = vi.fn();
  const reloadExtensions = vi.fn(async()=>{throw new OperationError('outcome_unknown');});
  const client = {localManagementConnection:()=>()=>true,extensions:()=>new Promise(()=>{}),reloadExtensions} as unknown as Client;
  const controller = new ExtensionController({client,store,toast});controller.onOpened();
  expect(await controller.reload()).toBe('unknown');
  expect(reloadExtensions).toHaveBeenCalledOnce();expect(toast).toHaveBeenCalledWith(expect.stringContaining('実行された可能性'));
  controller.resetForSession();
});


it('settles one accepted package install after the review closes by reading the same operation', async () => {
  const store=makeStore(createPinia()), target={scope:'user' as const}, digest='a'.repeat(64);
  let finish!:(value:unknown)=>void;
  const pending=new Promise(resolve=>{finish=resolve;});
  const write=vi.fn(async (id:string,key:string,d:string,kind:string,t:unknown,current:()=>boolean,sent:()=>void)=>{
    expect(current()).toBe(true);sent();return {operation_id:id,write_id:null,key,digest:d,change:{kind,target:t},status:'queued',changed:null,error:null,effect:'none',cleanup_incomplete:false,artifact:null,result:null};
  });
  const read=vi.fn(()=>pending);
  const client={localManagementConnection:()=>()=>true,extensions:()=>new Promise(()=>{}),changePackage:write,packageOperation:read} as unknown as Client;
  const controller=new ExtensionController({client,store,toast:vi.fn()});controller.onOpened();
  let visible=true;
  const result=controller.submitPackage('12345678-1234-4234-8234-123456789abc',digest,'package_install',target,()=>visible);
  await vi.waitFor(()=>expect(read).toHaveBeenCalledOnce());visible=false;
  const id=write.mock.calls[0]![0];
  expect(read).toHaveBeenCalledWith(id);
  finish({operation_id:id,write_id:'write',key:write.mock.calls[0]![1],digest,change:{kind:'package_install',target},status:'succeeded',changed:true,error:null,effect:'replaced',cleanup_incomplete:false,artifact:{install_id:'install',state:'complete'},result:{}});
  expect(await result).toBe('done');expect(write).toHaveBeenCalledOnce();
  expect([...store.operationResults.values()][0]).toMatchObject({operation_id:id,artifact:{state:'complete'}});
  controller.resetForSession();
});

it('pauses an accepted root operation during a machine switch and resumes the same receipt without replay', async()=>{
 const store=makeStore(createPinia()),digest='a'.repeat(64),key='project:item';let active=true;
 let resolveOld!:(value:unknown)=>void;
 const oldPoll=new Promise(resolve=>{resolveOld=resolve;});
 const write=vi.fn(async(id:string,_target:unknown,intent:unknown,_current:()=>boolean,sent:()=>void)=>{
  sent();return {operation_id:id,write_id:null,key,digest,change:intent,status:'queued',changed:null,error:null,effect:'none',cleanup_incomplete:false};
 });
 const receipt=(id:string)=>({operation_id:id,write_id:'write',key,digest,change:{kind:'approve'},status:'succeeded',changed:true,error:null,effect:'replaced',cleanup_incomplete:false});
 const read=vi.fn().mockReturnValueOnce(oldPoll).mockImplementation(async(id:string)=>receipt(id));
 const client={localManagementConnection:()=>()=>active,extensions:()=>new Promise(()=>{}),changeExtension:write,extensionOperation:read} as unknown as Client;
 const controller=new ExtensionController({client,store,active:()=>active,toast:vi.fn()});controller.onOpened();
 const result=controller.approve(key,digest);await vi.waitFor(()=>expect(read).toHaveBeenCalledTimes(1));
 const id=write.mock.calls[0]![0];active=false;controller.resetForMachineSwitch();controller.onOpened();
 expect(store.busy.has(key)).toBe(true);expect(read).toHaveBeenCalledTimes(1);
 resolveOld(receipt(id));await Promise.resolve();await Promise.resolve();
 expect(store.operationResults.size).toBe(0);
 active=true;controller.onOpened();expect(await result).toBe('done');
 expect(read).toHaveBeenCalledTimes(2);expect(read).toHaveBeenLastCalledWith(id);expect(write).toHaveBeenCalledTimes(1);
 expect(store.operationResults.get(id)).toMatchObject({status:'succeeded'});
 controller.resetForSession();expect(store.operationResults.size).toBe(0);
});

it('retains an unknown operation id across a switch and checks it only on explicit retry at root',async()=>{
 const store=makeStore(createPinia()),digest='a'.repeat(64),key='project:item';let active=true;
 const write=vi.fn(async(id:string,_target:unknown,intent:unknown,_current:()=>boolean,sent:()=>void)=>{
  sent();return {operation_id:id,write_id:null,key,digest,change:intent,status:'queued',changed:null,error:null,effect:'none',cleanup_incomplete:false};
 });
 const read=vi.fn().mockRejectedValueOnce(new OperationError('not_found')).mockImplementation(async(id:string)=>({operation_id:id,write_id:'write',key,digest,change:{kind:'approve'},status:'succeeded',changed:true,error:null,effect:'replaced',cleanup_incomplete:false}));
 const client={localManagementConnection:()=>()=>active,extensions:()=>new Promise(()=>{}),changeExtension:write,extensionOperation:read} as unknown as Client;
 const controller=new ExtensionController({client,store,active:()=>active,toast:vi.fn()});controller.onOpened();
 expect(await controller.approve(key,digest)).toBe('skipped');const id=write.mock.calls[0]![0];
 expect(store.operationUnknown.get(key)).toBe(id);
 active=false;controller.resetForMachineSwitch();controller.onOpened();await controller.retryOperation(key);
 expect(read).toHaveBeenCalledTimes(1);expect(store.operationUnknown.get(key)).toBe(id);
 active=true;controller.onOpened();expect(read).toHaveBeenCalledTimes(1);
 await controller.retryOperation(key);await vi.waitFor(()=>expect(store.operationResults.has(id)).toBe(true));
 expect(read).toHaveBeenLastCalledWith(id);expect(write).toHaveBeenCalledTimes(1);
 controller.resetForSession();expect(store.operationUnknown.size).toBe(0);expect(store.operationResults.size).toBe(0);
});
