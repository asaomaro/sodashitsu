import {afterEach,describe,expect,it,vi} from 'vitest';
import {AppClient,type AppCatalogTransport} from '../src/app-client';
import {appCatalog,type AppCatalog} from '../src/apps';
import {OperationError,type Phase} from '../src/client';
import {W,C} from './fixtures';
import {appCatalogFixture} from './app-fixtures';
const Q='88888888-8888-4888-8888-888888888888';
const tick=async()=>{for(let i=0;i<30;i++)await Promise.resolve();};
const stores:AppClient[]=[],release:(()=>void)[]=[];
afterEach(async()=>{const closing=stores.splice(0).map(store=>store.dispose());for(const done of release.splice(0))done();await Promise.all(closing);vi.useRealTimers();});
function catalog(workspace=W,revision=1):AppCatalog{const value=appCatalogFixture();value.workspace_id=workspace;value.source_revision=revision;for(const row of value.instances)row.workspace_id=workspace;return appCatalog(value);}
function deferred<T>(cleanup:T){let resolve!:(v:T)=>void;const promise=new Promise<T>(r=>{resolve=r;});release.push(()=>resolve(cleanup));return {promise,resolve};}
function fixture(){
 vi.useFakeTimers();vi.setSystemTime(0);
 const reads:{workspace:string;at:number;cancelled:Promise<void>|undefined}[]=[],updates:(string|null)[]=[];
 let answer:(workspace:string,cancelled?:Promise<void>)=>Promise<AppCatalog>=async workspace=>catalog(workspace);
 const transport:AppCatalogTransport&{phase:Phase;appGeneration:number}={phase:'ready',appGeneration:1,appCatalog(workspace,cancelled){reads.push({workspace,at:Date.now(),cancelled});return answer(workspace,cancelled);}};
 const store=new AppClient(transport,()=>updates.push(store.catalog?.workspace_id??null),()=>Date.now());stores.push(store);
 return {store,transport,reads,updates,setRead:(fn:typeof answer)=>{answer=fn;}};
}
describe('owned visible current app catalog',()=>{
 it('has no hidden idle timer and starts at most one actual read per two seconds including refreshes',async()=>{
  const f=fixture();await vi.advanceTimersByTimeAsync(10000);expect(f.reads).toHaveLength(0);expect(vi.getTimerCount()).toBe(0);
  f.store.view(W,true);await tick();expect(f.reads.map(v=>v.at)).toEqual([10000]);
  for(let i=0;i<5;i++){f.store.refresh();f.store.view(W,true);}
  await vi.advanceTimersByTimeAsync(1999);expect(f.reads).toHaveLength(1);expect(f.store.catalog).toBeNull();
  await vi.advanceTimersByTimeAsync(1);expect(f.reads.map(v=>v.at)).toEqual([10000,12000]);expect(f.store.catalog?.workspace_id).toBe(W);
  f.store.view(W,false);await vi.advanceTimersByTimeAsync(100000);expect(f.reads).toHaveLength(2);expect(vi.getTimerCount()).toBe(0);
 });
 it('cancels a changed workspace but owns the old read until settlement before issuing another',async()=>{
  const f=fixture(),old=deferred(catalog());let cancelled=false;f.setRead((_workspace,cancel)=>{void cancel?.then(()=>{cancelled=true;});return old.promise;});
  f.store.view(W,true);await tick();f.store.view(Q,true);await tick();expect(cancelled).toBe(true);expect(f.store.catalog).toBeNull();
  await vi.advanceTimersByTimeAsync(2000);expect(f.reads).toHaveLength(1);
  f.setRead(async workspace=>catalog(workspace));old.resolve(catalog());await tick();
  expect(f.reads.map(v=>v.workspace)).toEqual([W,Q]);expect(f.store.catalog?.workspace_id).toBe(Q);expect(f.updates.filter(v=>v===W)).toHaveLength(0);
 });
 it('rejects late old-epoch results and resumes only current reads after reconnect without resetting the rate',async()=>{
  const f=fixture(),old=deferred(catalog());f.setRead(()=>old.promise);f.store.view(W,true);await tick();
  f.transport.appGeneration=2;f.store.view(W,true);old.resolve(catalog());f.setRead(async workspace=>catalog(workspace));await tick();
  expect(f.store.catalog).toBeNull();expect(f.reads).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(1999);expect(f.reads).toHaveLength(1);await vi.advanceTimersByTimeAsync(1);expect(f.reads).toHaveLength(2);expect(f.store.catalog?.workspace_id).toBe(W);
  f.transport.phase='offline';f.store.view(W,true);await vi.advanceTimersByTimeAsync(10000);expect(f.reads).toHaveLength(2);expect(vi.getTimerCount()).toBe(0);
 });
 it('invalidates confirmation data on source changes and ignores an in-flight result from the former source',async()=>{
  const f=fixture();f.store.view(W,true);await tick();expect(f.store.catalog?.source_revision).toBe(1);
  const old=deferred(catalog(W,2));f.setRead(()=>old.promise);await vi.advanceTimersByTimeAsync(2000);expect(f.store.reading).toBe(true);
  const before=f.store.revision;f.store.refresh();expect(f.store.revision).toBeGreaterThan(before);expect(f.store.catalog).toBeNull();
  old.resolve(catalog(W,2));await tick();expect(f.store.catalog).toBeNull();
  f.setRead(async()=>catalog(W,3));await vi.advanceTimersByTimeAsync(2000);expect(f.store.catalog?.source_revision).toBe(3);
 });
 it('rejects wrong workspace and regressing revision, exposes fixed errors and recovers on a current read',async()=>{
  const f=fixture();f.setRead(async()=>catalog(W,5));f.store.view(W,true);await tick();expect(f.store.catalog?.source_revision).toBe(5);
  f.setRead(async()=>catalog(W,4));await vi.advanceTimersByTimeAsync(2000);expect(f.store.problem).toBe('protocol_error');expect(f.store.catalog).toBeNull();
  f.setRead(async()=>catalog(Q,6));await vi.advanceTimersByTimeAsync(2000);expect(f.store.problem).toBe('protocol_error');
  f.setRead(async()=>{throw new OperationError('PRIVATE_BODY_DO_NOT_DISPLAY');});await vi.advanceTimersByTimeAsync(2000);expect(f.store.problem).toBe('unavailable');
  f.setRead(async()=>catalog(W,6));await vi.advanceTimersByTimeAsync(2000);expect(f.store.problem).toBeNull();expect(f.store.catalog?.source_revision).toBe(6);
 });
 it('owns an immutable internal catalog rather than retaining transport or caller-mutated values',async()=>{
  const f=fixture(),value=catalog();f.setRead(async()=>value);f.store.view(W,true);await tick();
  value.candidates[0]!.selection.extension_key='mutated';const exposed=f.store.catalog!;expect(exposed.candidates[0]!.selection.extension_key).not.toBe('mutated');
  exposed.instances.length=0;expect(f.store.catalog!.instances).toHaveLength(2);
 });
 it('reset and hidden disposal cancel real pending work, join it and produce no late callbacks',async()=>{
  const f=fixture();let cancelled=false,settled=false;const result=deferred(catalog());
  f.setRead((_workspace,cancel)=>{void cancel?.then(()=>{cancelled=true;result.resolve(catalog());});return result.promise.finally(()=>{settled=true;});});
  f.store.view(W,true);await tick();f.store.reset();await tick();expect(cancelled).toBe(true);expect(settled).toBe(true);expect(f.store.catalog).toBeNull();expect(vi.getTimerCount()).toBe(0);
  const pending=deferred(catalog());let finished=false;f.setRead(()=>pending.promise.finally(()=>{finished=true;}));
  f.store.view(W,true);await vi.advanceTimersByTimeAsync(2000);const disposal=f.store.dispose();expect(f.store.dispose()).toBe(disposal);const updates=f.updates.length;let joined=false;void disposal.then(()=>{joined=true;});await tick();expect(joined).toBe(false);expect(finished).toBe(false);
  pending.resolve(catalog());await disposal;expect(finished).toBe(true);expect(joined).toBe(true);await vi.advanceTimersByTimeAsync(10000);expect(f.updates).toHaveLength(updates);expect(vi.getTimerCount()).toBe(0);
  f.store.view(W,true);expect(f.store.catalog).toBeNull();
 });
 it('accepts a new server epoch while preserving the actual connection generation fence',async()=>{
  const f=fixture();f.setRead(async()=>catalog(W,8));f.store.view(W,true);await tick();
  f.setRead(async()=>({...catalog(W,1),epoch:Q}));await vi.advanceTimersByTimeAsync(2000);expect(f.store.catalog?.epoch).toBe(Q);expect(f.store.catalog?.source_revision).toBe(1);expect(f.store.problem).toBeNull();
  expect(f.store.catalog?.epoch).not.toBe(C);f.transport.appGeneration++;expect(f.store.catalog).toBeNull();expect(f.store.problem).toBeNull();
 });
});
