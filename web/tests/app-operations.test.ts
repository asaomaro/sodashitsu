import {afterEach,describe,expect,it,vi} from 'vitest';
import {AppOperations,type AppOperationTransport} from '../src/app-operations';
import {appOperation,type AppIntent,type AppDomain,type AppOperation} from '../src/apps';
import {OperationError} from '../src/client';
import {W,T,P} from './fixtures';
import {I,appSelectionFixture,rawAppOperationFixture} from './app-fixtures';
const tick=async()=>{for(let i=0;i<100;i++)await Promise.resolve();};
const stores:AppOperations[]=[],release:(()=>void)[]=[];
afterEach(async()=>{const closing=stores.splice(0).map(store=>store.dispose());for(const done of release.splice(0))done();await Promise.all(closing);vi.useRealTimers();});
function deferred<T>(cleanup:T){let resolve!:(v:T)=>void;const promise=new Promise<T>(r=>{resolve=r;});release.push(()=>resolve(cleanup));return {promise,resolve};}
const intent=():AppIntent=>({kind:'config',expected_revision:1,change:{kind:'create',workspace_id:W,label:'App',selection:appSelectionFixture()}});
const queued=(id:string,domain:AppDomain='config')=>appOperation(rawAppOperationFixture(domain,id),domain);
function saved(id:string,domain:AppDomain='config',privateValue='done'):AppOperation{
 return appOperation({...rawAppOperationFixture(domain,id),status:'succeeded',effect:domain==='config'?'applied':'enqueued',delivery:domain==='config'?'unknown':'enqueued',result_json:domain==='config'?JSON.stringify({outcome:{tab_id:T,pane_id:P,instance_id:I},published:true,source_revision:2}):JSON.stringify({value:privateValue})},domain);
}
function fixture(){
 vi.useFakeTimers();let updates=0;
 const sends:{id:string;intent:AppIntent}[]=[],reads:{id:string;domain:AppDomain;cancelled?:Promise<void>}[]=[];
 let send:(id:string,intent:AppIntent)=>Promise<AppOperation>=async(id,intent)=>queued(id,intent.kind==='config'?'config':'call');
 let read:(id:string,domain:AppDomain,cancelled?:Promise<void>)=>Promise<AppOperation>=async(id,domain)=>queued(id,domain);
 const transport:AppOperationTransport&{appGeneration:number}={appGeneration:1,appMutate(id,intent){sends.push({id,intent});return send(id,intent);},appOperation(id,domain,cancelled){reads.push({id,domain,cancelled});return read(id,domain,cancelled);}};
 const store=new AppOperations(transport,()=>{updates++;});stores.push(store);store.setConnected(true);
 return {store,transport,sends,reads,updates:()=>updates,setSend:(fn:typeof send)=>{send=fn;},setRead:(fn:typeof read)=>{read=fn;}};
}
describe('application-scoped app intents and read-only results',()=>{
 it('owns one caller ID and immutable intent after the dialog is gone, without mutation replay',async()=>{
  const f=fixture(),id=crypto.randomUUID(),pending=deferred(queued(id));f.setSend(()=>pending.promise);
  const input=intent();f.store.submit(id,input);await tick();
  if(input.kind==='config'&&input.change.kind==='create')input.change.selection.extension_key='changed';
  expect(f.sends).toHaveLength(1);expect(f.sends[0]!.intent).toEqual(intent());expect(Object.isFrozen(f.sends[0]!.intent)).toBe(true);
  expect(()=>f.store.submit(id,intent())).toThrow('conflict');
  pending.resolve(queued(id));await tick();await vi.advanceTimersByTimeAsync(2000);expect(f.reads.map(v=>v.id)).toEqual([id]);expect(f.sends).toHaveLength(1);
 });
 it('limits automatic result reads to thirty cumulatively across reconnects and permits manual reads only',async()=>{
  const f=fixture(),id=crypto.randomUUID();f.store.submit(id,intent());await tick();
  await vi.advanceTimersByTimeAsync(20000);expect(f.reads).toHaveLength(10);
  f.store.setConnected(false);await vi.advanceTimersByTimeAsync(100000);expect(f.reads).toHaveLength(10);
  f.transport.appGeneration++;f.store.setConnected(true);await vi.advanceTimersByTimeAsync(50000);
  expect(f.reads).toHaveLength(30);expect(f.store.get(id)?.polls).toBe(30);expect(f.store.get(id)?.automatic).toBe(false);
  await f.store.read(id);expect(f.reads).toHaveLength(31);expect(f.store.get(id)?.polls).toBe(30);await vi.advanceTimersByTimeAsync(100000);expect(f.reads).toHaveLength(31);expect(f.sends).toHaveLength(1);
 });
 it('cancels old-generation reads, ignores their result and resumes current reads with the same ID',async()=>{
  const f=fixture(),id=crypto.randomUUID(),old=deferred(saved(id));let cancelled=false;
  f.store.submit(id,intent());await tick();f.setRead((_id,_domain,cancel)=>{void cancel?.then(()=>{cancelled=true;});return old.promise;});
  await vi.advanceTimersByTimeAsync(2000);f.store.setConnected(false);f.store.setConnected(true);await tick();expect(cancelled).toBe(true);
  old.resolve(saved(id));await tick();expect(f.store.get(id)?.record?.status).toBe('queued');
  f.setRead(async id=>saved(id));await vi.advanceTimersByTimeAsync(2000);expect(f.store.get(id)?.record?.status).toBe('succeeded');expect(f.store.get(id)?.polls).toBe(2);expect(f.sends).toHaveLength(1);
 });
 it('never infers non-execution from a post-attempt HTTP error or a missing known result',async()=>{
  const f=fixture(),ids:string[]=[];
  for(const code of ['invalid_input','unauthorized','forbidden','not_found','conflict','busy','observation_limit','outcome_unknown']){
   const id=crypto.randomUUID();ids.push(id);f.setSend(async()=>{throw new OperationError(code);});f.store.submit(id,intent());await tick();expect(f.store.get(id)?.uncertain).toBe(true);expect(f.store.get(id)?.record).toBeNull();
  }
  f.setRead(async()=>{throw new OperationError('not_found');});await vi.advanceTimersByTimeAsync(2000);expect(f.reads).toHaveLength(ids.length);
  for(const id of ids){expect(f.store.get(id)?.id).toBe(id);expect(f.store.get(id)?.uncertain).toBe(true);expect(f.store.get(id)?.automatic).toBe(false);}
  await vi.advanceTimersByTimeAsync(100000);expect(f.reads).toHaveLength(ids.length);expect(f.sends).toHaveLength(ids.length);
  expect(f.store.get(ids[1]!)?.forgetAllowed).toBe(true);
  f.store.forget(ids[1]!);expect(f.store.get(ids[1]!)).toBeNull();expect(f.sends).toHaveLength(ids.length);
  f.setRead(async id=>saved(id));await f.store.read(ids[0]!);expect(f.store.get(ids[0]!)?.record?.status).toBe('succeeded');expect(f.store.get(ids[0]!)?.uncertain).toBe(false);
 });
 it('checks result domain/ID/configuration outcome and recovers by reading without resubmission',async()=>{
  const f=fixture(),id=crypto.randomUUID();f.setSend(async()=>queued(crypto.randomUUID()));f.store.submit(id,intent());await tick();expect(f.store.get(id)?.error).toBe('protocol_error');expect(f.store.get(id)?.uncertain).toBe(true);
  f.setRead(async()=>saved(id,'call'));await f.store.read(id);expect(f.store.get(id)?.error).toBe('protocol_error');expect(f.store.get(id)?.automatic).toBe(false);
  f.setRead(async()=>appOperation({...saved(id),result_json:JSON.stringify({outcome:{closed:true},published:true,source_revision:2})},'config'));
  await f.store.read(id);expect(f.store.get(id)?.error).toBe('protocol_error');
  f.setRead(async()=>saved(id));await f.store.read(id);expect(f.store.get(id)?.record?.status).toBe('succeeded');expect(f.sends).toHaveLength(1);
 });
 it('can explicitly end tracking a queued app operation after the server loses its receipt',async()=>{
  const f=fixture(),id=crypto.randomUUID();
  f.store.submit(id,intent());await tick();
  expect(f.store.get(id)?.record?.status).toBe('queued');
  expect(()=>f.store.forget(id)).toThrow('busy');
  f.setRead(async()=>{throw new OperationError('not_found');});
  await vi.advanceTimersByTimeAsync(2000);
  expect(f.store.get(id)).toMatchObject({record:{status:'queued'},error:'not_found',automatic:false,forgetAllowed:true});
  f.store.forget(id);
  expect(f.store.get(id)).toBeNull();
  expect(f.sends).toHaveLength(1);
  expect(f.reads).toHaveLength(1);
 });
 it('refuses a thirty-third pending entry and evicts only an actually settled UI record',async()=>{
  const f=fixture(),ids=Array.from({length:32},()=>crypto.randomUUID());for(const id of ids)f.store.submit(id,intent());await tick();
  expect(()=>f.store.submit(crypto.randomUUID(),intent())).toThrow('busy');expect(f.sends).toHaveLength(32);expect(f.store.views).toHaveLength(32);
  f.setRead(async id=>saved(id));await f.store.read(ids[0]!);const next=crypto.randomUUID();f.store.submit(next,intent());await tick();expect(f.store.get(ids[0]!)).toBeNull();expect(f.store.get(ids[1]!)).not.toBeNull();expect(f.store.views).toHaveLength(32);expect(f.sends).toHaveLength(33);
 });
 it('logout clears private history but still bounds and owns outstanding mutation jobs across a new login',async()=>{
  const f=fixture(),gate=deferred<void>(undefined);f.setSend((id,input)=>gate.promise.then(()=>saved(id,input.kind==='config'?'config':'call','PRIVATE_OLD_RESULT')));
  const input:AppIntent={kind:'call',extension_key:'user:app-example',instance_id:I,operation:'echo',params_json:'{}'};
  for(let i=0;i<32;i++)f.store.submit(crypto.randomUUID(),input);await tick();f.store.reset();f.transport.appGeneration++;f.store.setConnected(true);
  expect(f.store.views).toEqual([]);expect(()=>f.store.submit(crypto.randomUUID(),input)).toThrow('busy');
  gate.resolve();await tick();expect(f.store.views).toEqual([]);const next=crypto.randomUUID();f.setSend(async id=>queued(id,'call'));f.store.submit(next,input);await tick();expect(f.store.views.map(v=>v.id)).toEqual([next]);expect(JSON.stringify(f.store.views)).not.toContain('PRIVATE_OLD_RESULT');
 });
 it('disposal cancels and joins current observations and in-flight mutations without claiming server cancellation',async()=>{
  const f=fixture(),a=crypto.randomUUID(),b=crypto.randomUUID(),pendingRead=deferred(saved(a)),pendingSend=deferred(queued(b));let cancelled=false;
  f.store.submit(a,intent());await tick();f.setRead((_id,_domain,cancel)=>{void cancel?.then(()=>{cancelled=true;});return pendingRead.promise;});await vi.advanceTimersByTimeAsync(2000);
  f.setSend(()=>pendingSend.promise);f.store.submit(b,intent());await tick();const disposal=f.store.dispose();expect(f.store.dispose()).toBe(disposal);const before=f.updates();let joined=false;void disposal.then(()=>{joined=true;});await tick();expect(cancelled).toBe(true);expect(joined).toBe(false);
  pendingRead.resolve(saved(a));await tick();expect(joined).toBe(false);pendingSend.resolve(queued(b));await disposal;expect(joined).toBe(true);expect(f.updates()).toBe(before);expect(f.sends).toHaveLength(2);expect(vi.getTimerCount()).toBe(0);
 });
 it('ignores an old mutation acknowledgement when the actual client epoch changes before composition catches up',async()=>{
  const f=fixture(),id=crypto.randomUUID(),pending=deferred(saved(id));f.setSend(()=>pending.promise);f.store.submit(id,intent());await tick();
  f.transport.appGeneration++;pending.resolve(saved(id));await tick();expect(f.store.get(id)?.record).toBeNull();expect(f.store.get(id)?.uncertain).toBe(true);expect(vi.getTimerCount()).toBe(0);
  f.setRead(async id=>saved(id));f.store.setConnected(true);await vi.advanceTimersByTimeAsync(2000);expect(f.store.get(id)?.record?.status).toBe('succeeded');expect(f.sends).toHaveLength(1);
 });
 it('keeps real configuration IO uncertainty pending and preserves applied cleanup errors as settled outcomes',async()=>{
  const f=fixture(),id=crypto.randomUUID();f.store.submit(id,intent());await tick();f.setRead(async()=>appOperation({...rawAppOperationFixture('config',id),status:'uncertain',effect:'unknown',delivery:'unknown'},'config'));
  await vi.advanceTimersByTimeAsync(2000);expect(f.store.get(id)?.polls).toBe(1);expect(f.store.get(id)?.automatic).toBe(true);
  f.setRead(async()=>appOperation({...rawAppOperationFixture('config',id),status:'uncertain',effect:'applied',delivery:'unknown',cleanup_incomplete:true,error:'persistence_failed',result_json:JSON.stringify({outcome:null,published:true,source_revision:2})},'config'));
  await vi.advanceTimersByTimeAsync(2000);expect(f.store.get(id)?.record?.effect).toBe('applied');expect(f.store.get(id)?.uncertain).toBe(true);await vi.advanceTimersByTimeAsync(10000);expect(f.reads).toHaveLength(2);
  for(let count=1;count<32;count++)f.store.submit(crypto.randomUUID(),intent());
  await tick();
  expect(()=>f.store.submit(crypto.randomUUID(),intent())).toThrow('busy');
  expect(f.store.get(id)?.record?.status).toBe('uncertain');
  expect(f.store.get(id)?.forgetAllowed).toBe(true);
  const running=f.store.views.find(entry=>entry.id!==id)!;
  expect(()=>f.store.forget(running.id)).toThrow('busy');
  const sends=f.sends.length,reads=f.reads.length;
  f.store.forget(id);
  expect(f.sends).toHaveLength(sends);expect(f.reads).toHaveLength(reads);
  expect(f.store.get(id)).toBeNull();
  expect(f.store.submit(crypto.randomUUID(),intent()).sending).toBe(true);
 });
 it('does not start a mutation queued before a disconnect and never replays it after reconnect',async()=>{
  const f=fixture(),id=crypto.randomUUID();f.store.submit(id,intent());f.store.setConnected(false);await tick();expect(f.sends).toHaveLength(0);expect(f.store.get(id)?.attempted).toBe(false);expect(f.store.get(id)?.uncertain).toBe(false);
  f.transport.appGeneration++;f.store.setConnected(true);await vi.advanceTimersByTimeAsync(10000);expect(f.sends).toHaveLength(0);expect(f.reads).toHaveLength(0);
 });
 it('coalesces concurrent manual reads and never returns a record from a removed authentication scope',async()=>{
  const f=fixture(),id=crypto.randomUUID(),pending=deferred(saved(id));f.store.submit(id,intent());await tick();f.setRead(()=>pending.promise);
  const one=f.store.read(id),two=f.store.read(id);const observed=Promise.all([expect(one).rejects.toThrow('stale_connection'),expect(two).rejects.toThrow('stale_connection')]);await tick();expect(f.reads).toHaveLength(1);
  f.store.reset();pending.resolve(saved(id));await observed;expect(f.store.views).toEqual([]);
 });
});

describe('current configuration result variants',()=>{
 it('matches each successful outcome to its immutable intent and returns private record copies',async()=>{
  const f=fixture();const selection=appSelectionFixture();
  const cases:[AppIntent,object][]=[
   [{kind:'config',expected_revision:1,change:{kind:'add_view',tab_id:T,pane_id:P,view_id:'details',target:'pane',placement:'right',selection}},{instance_id:I}],
   [{kind:'config',expected_revision:1,change:{kind:'move_view',instance_id:I,placement:'float',selection}},{updated:true}],
   [{kind:'config',expected_revision:1,change:{kind:'set_project',workspace_id:W,project_dir:null}},{updated:true}],
   [{kind:'config',expected_revision:1,change:{kind:'remove_view',instance_id:I}},{closed:true}],
   [{kind:'config',expected_revision:1,change:{kind:'close_pane',pane_id:P}},{closed:true}],
   [{kind:'config',expected_revision:1,change:{kind:'close_tab',tab_id:T}},{closed:true}],
  ];
  for(const [input,outcome] of cases){const id=crypto.randomUUID();f.setSend(async()=>appOperation({...saved(id),result_json:JSON.stringify({outcome,published:true,source_revision:2})},'config'));f.store.submit(id,input);await tick();expect(f.store.get(id)?.record?.status).toBe('succeeded');const exposed=f.store.get(id)!;exposed.record!.error='modified';expect(f.store.get(id)?.record?.error).toBeNull();}
 });
});

it('checks the current owner immediately before physical dispatch and never sends an invalidated intent',async()=>{
 const f=fixture(),id=crypto.randomUUID();let current=true;
 f.store.submit(id,intent(),()=>current);current=false;await tick();
 expect(f.sends).toEqual([]);expect(f.store.get(id)?.attempted).toBe(false);expect(f.store.get(id)?.error).toBe('stale_connection');
 await vi.advanceTimersByTimeAsync(10000);expect(f.reads).toEqual([]);
});

it('accepts a published perspective no-op as an updated=false result',async()=>{
 const f=fixture(),id=crypto.randomUUID();
 f.setSend(async id=>appOperation({...rawAppOperationFixture('config',id),status:'succeeded',effect:'applied',delivery:'unknown',result_json:JSON.stringify({outcome:{updated:false},published:true,source_revision:2})},'config'));
 f.store.submit(id,{kind:'config',expected_revision:1,change:{kind:'set_perspective',tab_id:T,perspective:'terminal'}});await tick();
 expect(f.store.get(id)?.record?.status).toBe('succeeded');expect(f.store.get(id)?.error).toBeNull();expect(f.sends).toHaveLength(1);
});
