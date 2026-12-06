import { expect, it, vi } from 'vitest';
import { NativeMachineSwitch } from './native-machine-switch';
import { MachineTransport } from '../src/machine-scope';
import type { MachineClient } from '../src/machine-client';
import type { MachineCatalog, MachineScope } from '../src/machine-model';

const runtime='10000000-0000-4000-8000-000000000001', machine='10000000-0000-4000-8000-000000000002';
const profile='10000000-0000-4000-8000-000000000003', peer='10000000-0000-4000-8000-000000000004';
const scopeId='10000000-0000-4000-8000-000000000005', connA='10000000-0000-4000-8000-000000000006';
const connB='10000000-0000-4000-8000-000000000007', connC='10000000-0000-4000-8000-000000000008';
const another='10000000-0000-4000-8000-000000000009';
const scope=(connection_id:string,scope_id=scopeId):MachineScope=>({scope_id,runtime_id:runtime,machine_id:machine,profile_generation:profile,connection_id,peer_instance_id:peer,capabilities:['workspace-v1','terminal-v1']});
const catalog=(connection_id:string, changes:Record<string,unknown>={}):MachineCatalog=>({runtime_id:runtime,revision:'10000000-0000-4000-8000-000000000010',machines:[{
 id:machine,label:'B',target:'host',remote_state_dir:'/state',enabled:true,profile_generation:profile,status:'online',connection_id,peer_instance_id:peer,error:null,last_response_ms:1,...changes,
}] as MachineCatalog['machines']});
function deferred<T>() {let resolve!:(v:T)=>void;const promise=new Promise<T>(r=>{resolve=r;});return {promise,resolve};}
function fixture() {
 const open=vi.fn(),resume=vi.fn(),force=vi.fn(),problem=vi.fn();
 const route=new NativeMachineSwitch({open} as unknown as MachineClient,'local',resume,force,problem);
 const a=scope(connA),transport=new MachineTransport(a);route.observe(catalog(connA));route.installed({kind:'machine',scope:a,transport});
 return {route,transport,open,resume,force,problem};
}

it('discards a delayed previous physical connection and resumes only the latest',async()=>{
 const f=fixture(),b=deferred<MachineScope>(),c=deferred<MachineScope>();f.open.mockReturnValueOnce(b.promise).mockReturnValueOnce(c.promise);
 f.route.observe(catalog(connB));await vi.waitFor(()=>expect(f.open).toHaveBeenCalledTimes(1));
 f.route.observe(catalog(connC));b.resolve(scope(connB));await vi.waitFor(()=>expect(f.open).toHaveBeenCalledTimes(2));
 expect(f.resume).not.toHaveBeenCalled();c.resolve(scope(connC));await vi.waitFor(()=>expect(f.resume).toHaveBeenCalledTimes(1));
 expect(f.transport.connection).toBe(connC);
});

it('does not resume a delayed open after catalog authority is lost',async()=>{
 const f=fixture(),b=deferred<MachineScope>();f.open.mockReturnValue(b.promise);
 f.route.observe(catalog(connB));await vi.waitFor(()=>expect(f.open).toHaveBeenCalledTimes(1));f.route.observe(null);b.resolve(scope(connB));
 await vi.waitFor(()=>expect(f.transport.connection).toBeNull());await Promise.resolve();expect(f.resume).not.toHaveBeenCalled();
});

it.each([{profile_generation:another},{peer_instance_id:another}])('forces local on changed profile or peer: %o',change=>{
 const f=fixture();f.route.observe(catalog(connB,change));expect(f.force).toHaveBeenCalledOnce();expect(f.transport.connection).toBeNull();expect(f.open).not.toHaveBeenCalled();
});

it('requires explicit reselection after a newly allocated scope, without repeated open',async()=>{
 const f=fixture();f.open.mockResolvedValue(scope(connB,another));f.route.observe(catalog(connB));
 await vi.waitFor(()=>expect(f.problem).toHaveBeenCalledOnce());expect(f.transport.connection).toBeNull();
 f.route.observe(catalog(connB));f.route.scopeExpired();await Promise.resolve();expect(f.open).toHaveBeenCalledTimes(1);expect(f.resume).not.toHaveBeenCalled();
 const next=scope(connB,another);f.route.installed({kind:'machine',scope:next,transport:new MachineTransport(next)});
 expect(f.route.ready(machine)).toBe(true);
});

it('old recovery cannot resume after logout and a subsequent login',async()=>{
 const f=fixture(),b=deferred<MachineScope>();f.open.mockReturnValue(b.promise);f.route.observe(catalog(connB));
 await vi.waitFor(()=>expect(f.open).toHaveBeenCalledTimes(1));f.route.clear();f.route.reset();f.route.observe(catalog(connB));b.resolve(scope(connB));
 await Promise.resolve();await Promise.resolve();expect(f.resume).not.toHaveBeenCalled();expect(f.transport.connection).toBeNull();
});

it('rejects prepared open when catalog authority changes before settlement',async()=>{
 const f=fixture(),b=deferred<MachineScope>();f.open.mockReturnValue(b.promise);f.route.observe(catalog(connA));
 const pending=f.route.prepare(machine,new AbortController().signal,()=>true);f.route.observe(null);b.resolve(scope(connA));
 await expect(pending).rejects.toThrow('machine_changed');
});

it('forces local when root runtime identity changes',()=>{
 const f=fixture();f.route.observe({...catalog(connB),runtime_id:another});
 expect(f.force).toHaveBeenCalledOnce();expect(f.transport.connection).toBeNull();expect(f.open).not.toHaveBeenCalled();
});

it('captures only the actual live physical remote binding and retires it on rotation',()=>{
 const f=fixture(),captured=f.route.capturePreviewRemote();expect(captured).toBeDefined();
 expect(captured?.machine_id).toBe(machine);expect(captured?.scope_id).toBe(scopeId);expect(captured?.connection_id).toBe(connA);expect(captured?.current()).toBe(true);
 f.open.mockReturnValue(new Promise(()=>{}));f.route.observe(catalog(connB));
 expect(captured?.current()).toBe(false);expect(f.route.capturePreviewRemote()).toBeUndefined();
});


it('desktop capture requires the current physical binding capability after rebind',()=>{
 const route=new NativeMachineSwitch({open:vi.fn(()=>new Promise(()=>{}))} as unknown as MachineClient,'local',()=>{},()=>{},()=>{});
 const first={...scope(connA),capabilities:['workspace-v1','terminal-v1','desktop-view-v1']} as MachineScope;
 const transport=new MachineTransport(first);route.observe(catalog(connA));route.installed({kind:'machine',scope:first,transport});
 const captured=route.captureDesktopRemote();expect(captured?.current()).toBe(true);
 route.observe(catalog(connB));expect(captured?.current()).toBe(false);
 expect(transport.rebind(scope(connB))).toBe(true);expect(route.captureDesktopRemote()).toBeUndefined();
});

it('CDP capture retires when a rebound physical scope loses its capability',()=>{
 const route=new NativeMachineSwitch({open:vi.fn(()=>new Promise(()=>{}))} as unknown as MachineClient,'local',()=>{},()=>{},()=>{});
 const first={...scope(connA),capabilities:['workspace-v1','terminal-v1','cdp-view-v1']} as MachineScope;
 const transport=new MachineTransport(first);route.observe(catalog(connA));route.installed({kind:'machine',scope:first,transport});
 const captured=route.captureCdpRemote();expect(captured?.current()).toBe(true);
 route.observe(catalog(connB));expect(captured?.current()).toBe(false);
 expect(transport.rebind(scope(connB))).toBe(true);expect(route.captureCdpRemote()).toBeUndefined();
});
