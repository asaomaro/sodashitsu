import {afterEach,beforeEach,describe,it,expect,vi} from 'vitest';
import {AgentClient,type AgentContext,type AgentTransport} from '../src/agent-client';
import {OperationError,type Phase} from '../src/client';
import {ProtocolError} from '../src/protocol';
import type {AgentSnapshot,AgentTarget} from '../src/agent-observation';
import {agentTargetFixture as target,agentSnapshotFixture as snapshot,OTHER} from './agent-fixtures';
const tick=async()=>{for(let i=0;i<60;i++)await Promise.resolve();};
interface Call {target:AgentTarget;cancelled:boolean;resolve:(value:AgentSnapshot)=>void;reject:(error:unknown)=>void}
class Transport implements AgentTransport {
 phase:Phase='ready';agentGeneration=1;calls:Call[]=[];active=0;maximum=0;
 async agentObserve(target:AgentTarget,cancelled?:Promise<void>):Promise<AgentSnapshot>{
  let resolve!:(value:AgentSnapshot)=>void,reject!:(error:unknown)=>void;const promise=new Promise<AgentSnapshot>((yes,no)=>{resolve=yes;reject=no;});
  const call={target,cancelled:false,resolve,reject};this.calls.push(call);this.active++;this.maximum=Math.max(this.maximum,this.active);
  void cancelled?.then(()=>{call.cancelled=true;});
  try{return await promise;}finally{this.active--;}
 }
}
const ctx=(change:Partial<AgentContext>={}):AgentContext=>({workspace:target().workspace_id,pane:target().pane_id,run:target().run_id,project:null,running:true,...change});
const owners:{owner:AgentClient;transport:Transport}[]=[];
function fixture(remoteClock=false){const transport=new Transport();let changes=0;const owner=new AgentClient(transport,()=>{changes++;},Date.now,remoteClock);owners.push({owner,transport});owner.update(ctx());return {owner,transport,changes:()=>changes};}
async function complete(f:ReturnType<typeof fixture>,index=0,value:AgentSnapshot=snapshot(Date.now())){f.transport.calls[index]!.resolve(value);await tick();}
beforeEach(()=>{vi.useFakeTimers();vi.setSystemTime(1000);});
afterEach(async()=>{for(const f of owners.splice(0)){const disposed=f.owner.dispose();for(const call of f.transport.calls)call.resolve(snapshot(Date.now()));await disposed;}vi.useRealTimers();});
describe('one actual promise and current readonly agent view',()=>{
 it('uses elapsed time for a remote observation made by a peer with an earlier clock',async()=>{
  vi.setSystemTime(1_000_000);
  const f=fixture(true);f.owner.open();await tick();await vi.advanceTimersByTimeAsync(500);
  await complete(f,0,snapshot(1000));
  expect(f.owner.snapshot?.observed_at).toBe(1000);expect(f.owner.stale).toBe(false);
  await vi.advanceTimersByTimeAsync(4499);expect(f.owner.snapshot).not.toBeNull();
  await vi.advanceTimersByTimeAsync(1);expect(f.owner.snapshot).toBeNull();expect(f.owner.stale).toBe(true);
  expect(f.transport.calls).toHaveLength(1);
 });
 it('does not poll without explicit open or refresh and never treats a result as a grant',async()=>{
  const f=fixture();await tick();expect(f.transport.calls).toHaveLength(0);f.owner.update(ctx());await vi.advanceTimersByTimeAsync(1000);expect(f.transport.calls).toHaveLength(0);
  f.owner.open();await tick();expect(f.owner.visible).toBe(true);expect(f.owner.waiting).toBe(true);expect(f.transport.calls[0]!.target).toEqual(target());
  f.owner.open();await tick();expect(f.transport.calls).toHaveLength(1);await complete(f);expect(f.owner.snapshot?.agent?.evidence).toBe('screen_idle');expect(f.owner.waiting).toBe(false);
  expect(Object.hasOwn(f.owner.snapshot!,'ready')).toBe(false);expect(Object.hasOwn(f.owner.snapshot!,'grant')).toBe(false);
  f.owner.refresh();await tick();expect(f.transport.calls).toHaveLength(2);expect(f.owner.snapshot).toBeNull();await complete(f,1);
 });
 it('rejects duplicate pending refresh without adding an actual call or hidden intent',async()=>{
  const f=fixture();f.owner.open();await tick();expect(()=>f.owner.refresh()).toThrow(new OperationError('agent_busy'));expect(f.transport.calls).toHaveLength(1);
  await complete(f);await tick();expect(f.transport.calls).toHaveLength(1);
 });
 it('does not start IO when open closes before its dispatch microtask',async()=>{
  const f=fixture();f.owner.open();f.owner.close();await tick();expect(f.transport.calls).toHaveLength(0);expect(f.owner.visible).toBe(false);
 });
 it('keeps the actual slot on close until its fetch settles and discards the late result',async()=>{
  const f=fixture();f.owner.open();await tick();f.owner.close();await tick();expect(f.transport.active).toBe(1);expect(f.transport.calls[0]!.cancelled).toBe(true);
  await complete(f);expect(f.owner.snapshot).toBeNull();expect(f.owner.visible).toBe(false);expect(f.transport.active).toBe(0);
 });
 it('retains only the latest explicit open while an old cancelled promise still owns its slot',async()=>{
  const f=fixture();f.owner.open();await tick();f.owner.close();f.owner.update(ctx({pane:OTHER}));f.owner.open();f.owner.close();f.owner.update(ctx({run:OTHER}));f.owner.open();await tick();
  expect(f.transport.calls).toHaveLength(1);expect(f.owner.waiting).toBe(true);expect(f.transport.active).toBe(1);
  await complete(f);expect(f.transport.calls).toHaveLength(2);expect(f.transport.calls[1]!.target.run_id).toBe(OTHER);expect(f.transport.maximum).toBe(1);
  await complete(f,1,{...snapshot(Date.now()),run_id:OTHER});expect(f.owner.snapshot?.run_id).toBe(OTHER);
 });
 it.each(['workspace','pane','run','project','running'] as const)('closes on a changed %s without automatically observing its new context',async(field)=>{
  const f=fixture();f.owner.open();await tick();const change=field==='project'?{project:'/private'}:field==='running'?{running:false}:{[field]:OTHER};
  f.owner.update(ctx(change));await tick();expect(f.owner.visible).toBe(false);expect(f.owner.snapshot).toBeNull();expect(f.transport.calls[0]!.cancelled).toBe(true);
  await complete(f);expect(f.transport.calls).toHaveLength(1);expect(f.owner.snapshot).toBeNull();
 });
 it('rejects an old result after close and reopen of the exact same context',async()=>{
  const f=fixture();f.owner.open();await tick();f.owner.close();f.owner.open();await tick();expect(f.transport.calls).toHaveLength(1);
  await complete(f);expect(f.transport.calls).toHaveLength(2);expect(f.owner.snapshot).toBeNull();expect(f.transport.maximum).toBe(1);
  await complete(f,1);expect(f.owner.snapshot).not.toBeNull();
 });
 it('observes project ABA publications separately even when the final literal matches',async()=>{
  const f=fixture();f.owner.open();await tick();const generation=f.owner.generation;f.owner.update(ctx({project:'/private'}));f.owner.update(ctx());
  expect(f.owner.generation).toBeGreaterThan(generation);await complete(f);expect(f.owner.visible).toBe(false);expect(f.owner.snapshot).toBeNull();expect(f.transport.calls).toHaveLength(1);
 });
 it.each(['offline','auth_required','reconnecting','protocol_error'] as const)('closes and rejects late results after actual phase %s',async(phase)=>{
  const f=fixture();f.owner.open();await tick();f.transport.phase=phase;f.owner.update(ctx());await complete(f);expect(f.owner.visible).toBe(false);expect(f.owner.snapshot).toBeNull();expect(()=>f.owner.open()).toThrow(OperationError);
  f.transport.phase='ready';f.owner.update(ctx());await tick();expect(f.transport.calls).toHaveLength(1);expect(f.owner.visible).toBe(false);
 });
 it('rejects another actual epoch even before the caller delivers its view update',async()=>{
  const f=fixture();f.owner.open();await tick();f.transport.agentGeneration++;await complete(f);expect(f.owner.snapshot).toBeNull();expect(f.owner.available).toBe(false);
  f.owner.update(ctx());expect(f.owner.visible).toBe(false);expect(f.transport.calls).toHaveLength(1);
 });
 it('hidden/page return and deleted target never create a new observation',async()=>{
  const f=fixture();f.owner.open();await tick();f.owner.update(ctx(),false);expect(f.owner.visible).toBe(false);expect(()=>f.owner.open()).toThrow(OperationError);f.owner.update(ctx(),true);
  await complete(f);expect(f.transport.calls).toHaveLength(1);f.owner.open();await tick();f.owner.update(null);await complete(f,1);expect(f.owner.context).toBeNull();expect(f.owner.visible).toBe(false);expect(f.owner.snapshot).toBeNull();
 });
 it('distinguishes known stopped, missing run and unknown status without inventing IO',async()=>{
  const f=fixture();for(const [change,reason] of [[{run:target().run_id,running:false},'not_running'],[{run:null,running:false},'not_running'],[{run:null,running:null},'unconfirmed'],[{run:null,running:true},'unconfirmed']] as const){
   f.owner.update(ctx(change));f.owner.open();await tick();expect(f.owner.visible).toBe(true);expect(f.owner.reason).toBe(reason);expect(f.owner.available).toBe(false);expect(f.transport.calls).toHaveLength(0);f.owner.close();
  }
 });
 it('expires five seconds from request start, clears data, and never uses the timer to poll',async()=>{
  const f=fixture();f.owner.open();await tick();await vi.advanceTimersByTimeAsync(1000);await complete(f,0,snapshot(1000));await vi.advanceTimersByTimeAsync(3999);
  expect(f.owner.snapshot).not.toBeNull();await vi.advanceTimersByTimeAsync(1);expect(f.owner.snapshot).toBeNull();expect(f.owner.stale).toBe(true);expect(f.owner.visible).toBe(true);expect(f.transport.calls).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(30000);expect(f.transport.calls).toHaveLength(1);f.owner.refresh();await tick();expect(f.transport.calls).toHaveLength(2);
 });
 it('caps a delayed future-clock reply at local request start plus five seconds',async()=>{
  const f=fixture();f.owner.open();await tick();await vi.advanceTimersByTimeAsync(4000);await complete(f,0,snapshot(900000));
  await vi.advanceTimersByTimeAsync(999);expect(f.owner.snapshot).not.toBeNull();await vi.advanceTimersByTimeAsync(1);
  expect(f.owner.snapshot).toBeNull();expect(f.owner.stale).toBe(true);expect(f.transport.calls).toHaveLength(1);
 });
 it('honors an earlier server deadline rather than extending it to the local cap',async()=>{
  const f=fixture();f.owner.open();await tick();await complete(f,0,snapshot(1));
  await vi.advanceTimersByTimeAsync(4001);expect(f.owner.snapshot).toBeNull();expect(f.owner.stale).toBe(true);expect(f.transport.calls).toHaveLength(1);
 });
 it('does not extend freshness for a future server clock or a backward local clock after receipt',async()=>{
  const f=fixture();f.owner.open();await tick();await complete(f,0,snapshot(900000));vi.setSystemTime(900);await vi.advanceTimersByTimeAsync(5000);
  expect(f.owner.stale).toBe(true);expect(f.owner.snapshot).toBeNull();expect(f.transport.calls).toHaveLength(1);
 });
 it.each(['delayed','backward','expired','server-stale'] as const)('does not adopt a %s result',async(kind)=>{
  const f=fixture();f.owner.open();await tick();if(kind==='delayed')await vi.advanceTimersByTimeAsync(5000);if(kind==='backward')vi.setSystemTime(999);
  const value=kind==='expired'?snapshot(1):kind==='server-stale'?{...snapshot(1000),status:'stale' as const,agent:null}:snapshot(1000);
  if(kind==='expired')vi.setSystemTime(6000);
  await complete(f,0,value);expect(f.owner.snapshot).toBeNull();expect(f.owner.stale).toBe(true);expect(f.transport.calls).toHaveLength(1);
 });
 it.each(['agent_changed','agent_not_found','agent_cancelled','unauthorized','stale_connection'])('closes on authoritative %s and never retries',async(code)=>{
  const f=fixture();f.owner.open();await tick();f.transport.calls[0]!.reject(new OperationError(code));await tick();expect(f.owner.visible).toBe(false);expect(f.owner.snapshot).toBeNull();expect(f.owner.problem).toBe(code);expect(f.transport.calls).toHaveLength(1);
 });
 it('keeps definite failures bounded, clears prior data, and permits only explicit retry',async()=>{
  const f=fixture();f.owner.open();await tick();await complete(f);f.owner.refresh();await tick();f.transport.calls[1]!.reject(new Error('private host path'));await tick();expect(f.owner.problem).toBe('unavailable');expect(f.owner.snapshot).toBeNull();expect(f.owner.visible).toBe(true);expect(f.transport.calls).toHaveLength(2);
  f.owner.refresh();await tick();f.transport.calls[2]!.reject(new OperationError('private OS exception'));await tick();expect(f.owner.problem).toBe('unavailable');
 });
 it('validates actual returned metadata and rejects a different run or forged ready field',async()=>{
  const f=fixture();f.owner.open();await tick();await complete(f,0,{...snapshot(),run_id:OTHER});expect(f.owner.problem).toBe('protocol_error');expect(f.owner.snapshot).toBeNull();
  f.owner.refresh();await tick();await complete(f,1,{...snapshot(),ready:true} as unknown as AgentSnapshot);expect(f.owner.problem).toBe('protocol_error');expect(f.owner.snapshot).toBeNull();
 });
 it('rejects invalid context without changing a current valid view',async()=>{
  const f=fixture();f.owner.open();await tick();expect(()=>f.owner.update(ctx({pane:'old-1'}))).toThrow(ProtocolError);expect(()=>f.owner.update(ctx({project:'relative'}))).toThrow(ProtocolError);
  await complete(f);expect(f.owner.snapshot).not.toBeNull();expect(f.owner.visible).toBe(true);
 });
 it('dispose signals cancel but awaits the real promise, and cannot reopen or publish later',async()=>{
  const f=fixture();f.owner.open();await tick();let done=false;const disposal=f.owner.dispose().then(()=>{done=true;});await tick();expect(done).toBe(false);expect(f.transport.calls[0]!.cancelled).toBe(true);expect(f.owner.visible).toBe(false);
  await complete(f);await disposal;expect(done).toBe(true);expect(f.owner.snapshot).toBeNull();expect(()=>f.owner.open()).toThrow(OperationError);expect(f.transport.calls).toHaveLength(1);
 });
});
