import { describe, expect, it, vi } from 'vitest';
import { MachineSwitcher, type MachineSwitcherPorts, type PreparedMachine } from '../adopted/packages/web/src/actions/MachineSwitcher';
import type { MachineScope } from '../src/machine-model';
import type { MachineTransport } from '../src/machine-scope';

function deferred<T>() { let resolve!:(value:T)=>void, reject!:(error:unknown)=>void; const promise=new Promise<T>((a,b)=>{resolve=a;reject=b;});return {promise,resolve,reject}; }
function destination(id:string) {
 const transport={dispose:vi.fn(),suspend:vi.fn()} as unknown as MachineTransport;
 return {kind:'machine' as const,scope:{machine_id:id} as MachineScope,transport};
}
function setup() {
 let selected='local',valid=true,ready=true;
 const events:string[]=[];
 const ports:MachineSwitcherPorts={
  selectedId:()=>selected,readyHere:()=>ready,isSelectable:()=>true,
  prepare:async id=>destination(id),valid:()=>valid,approve:async()=>true,report:vi.fn(),
  selectMachine:id=>{events.push('select '+id);selected=id;},setViewScope:()=>{},setSeenScope:()=>{},
  rememberView:()=>{},forgetStoredView:()=>{},focusWorkspaceHere:vi.fn(),
  resetNotifications:()=>{},resetBaseline:()=>{},clearSession:()=>{},resetView:()=>{},
  retire:()=>{events.push('retire');return {};},nextTick:async()=>{},disposeTerminals:()=>events.push('dispose'),
  install:()=>events.push('install'),start:()=>events.push('start'),focusOnReady:vi.fn(),
 };
 return {ports,events,setValid:(v:boolean)=>{valid=v;},setReady:(v:boolean)=>{ready=v;},selected:()=>selected};
}

describe('checked native machine switching',()=>{
 it('discards a slow superseded open and commits only the fast intent',async()=>{
  const h=setup(),a=destination('a'),b=destination('b'),slow=deferred<PreparedMachine>();
  h.ports.prepare=vi.fn(id=>id==='a'?slow.promise:Promise.resolve(b));const sw=new MachineSwitcher(h.ports);
  const first=sw.switchTo('a'),second=sw.switchTo('b');expect(await second).toBe(true);slow.resolve(a);expect(await first).toBe(false);
  expect(a.transport.dispose).toHaveBeenCalledOnce();expect(h.selected()).toBe('b');expect(h.events).toEqual(['retire','select b','dispose','install','start']);
 });
 it('same selected intent cancels pending open without clearing the origin',async()=>{
  const h=setup(),a=destination('a'),slow=deferred<PreparedMachine>();h.ports.prepare=()=>slow.promise;
  const sw=new MachineSwitcher(h.ports),first=sw.switchTo('a');expect(await sw.switchTo('local',{workspaceId:'w'})).toBe(false);
  slow.resolve(a);expect(await first).toBe(false);expect(a.transport.dispose).toHaveBeenCalledOnce();expect(h.ports.focusWorkspaceHere).toHaveBeenCalledWith('w');expect(h.events).toEqual([]);
 });
 it('failed prepare and stale catalog before retirement preserve the current view',async()=>{
  const h=setup();h.ports.prepare=async()=>{throw Error('offline');};const sw=new MachineSwitcher(h.ports);
  expect(await sw.switchTo('a')).toBe(false);expect(h.selected()).toBe('local');expect(h.events).toEqual([]);
  const a=destination('a');h.ports.prepare=async()=>a;h.ports.approve=async()=>{h.setValid(false);return true;};
  expect(await sw.switchTo('a')).toBe(false);expect(a.transport.dispose).toHaveBeenCalledOnce();expect(h.events).toEqual([]);
 });
 it('installs a suspended destination if its catalog changes after retirement',async()=>{
  const h=setup(),a=destination('a'),tick=deferred<void>();h.ports.prepare=async()=>a;h.ports.nextTick=()=>tick.promise;
  const sw=new MachineSwitcher(h.ports),job=sw.switchTo('a');await vi.waitFor(()=>expect(h.events).toContain('select a'));
  h.setValid(false);tick.resolve();expect(await job).toBe(false);expect(a.transport.suspend).toHaveBeenCalledOnce();
  expect(h.events).toEqual(['retire','select a','dispose','install']);expect(h.ports.report).toHaveBeenCalled();
 });
 it('serializes a newer intent arriving after retirement, and focuses only its first ready',async()=>{
  const h=setup(),tick=deferred<void>();let calls=0;h.ports.nextTick=()=>++calls===1?tick.promise:Promise.resolve();
  const sw=new MachineSwitcher(h.ports),first=sw.switchTo('a',{workspaceId:'old'});
  await vi.waitFor(()=>expect(h.events).toContain('select a'));
  const second=sw.switchTo('b',{workspaceId:'new'});tick.resolve();expect(await first).toBe(false);expect(await second).toBe(true);
  expect(h.events).toEqual(['retire','select a','dispose','install','start','retire','select b','dispose','install','start']);
  sw.onOpened();sw.onOpened();expect(h.ports.focusOnReady).toHaveBeenCalledTimes(1);
  expect(h.ports.focusOnReady).toHaveBeenCalledWith({workspaceId:'new'},expect.any(Function));
 });
 it('consumes the retirement token without starting if nextTick rejects and permits retry',async()=>{
  const h=setup(),a=destination('a');let calls=0;
  h.ports.prepare=async id=>id==='a'?a:destination(id);
  h.ports.nextTick=async()=>{if(++calls===1)throw Error('flush failed');};
  let outstanding:object|null=null;
  h.ports.retire=()=>{if(outstanding)throw Error('invalid_request');h.events.push('retire');return outstanding={};};
  h.ports.install=token=>{expect(token).toBe(outstanding);outstanding=null;h.events.push('install');};
  const sw=new MachineSwitcher(h.ports);
  expect(await sw.switchTo('a')).toBe(false);
  expect(a.transport.suspend).toHaveBeenCalledOnce();expect(a.transport.dispose).not.toHaveBeenCalled();
  expect(h.events).toEqual(['retire','select a','install']);expect(h.ports.report).toHaveBeenCalled();
  expect(await sw.switchTo('b')).toBe(true);
  expect(h.events).toEqual(['retire','select a','install','retire','select b','dispose','install','start']);
 });

 it('waits for a retired handoff before logout permits a queued login',async()=>{
  const h=setup(),tick=deferred<void>(),a=destination('a');h.ports.prepare=async()=>a;h.ports.nextTick=()=>tick.promise;
  const sw=new MachineSwitcher(h.ports),job=sw.switchTo('a');await vi.waitFor(()=>expect(h.events).toContain('select a'));
  sw.invalidate();h.setValid(false);let login=false;const after=sw.settled().then(()=>{login=true;});
  await Promise.resolve();expect(login).toBe(false);tick.resolve();expect(await job).toBe(false);await after;
  expect(login).toBe(true);expect(a.transport.suspend).toHaveBeenCalledOnce();expect(h.events).toEqual(['retire','select a','dispose','install']);
 });

});
