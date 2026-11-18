import {afterEach,describe,it,expect,vi} from 'vitest';
import {WorkClient,type WorkTransport} from '../src/work-client';
import {OperationError,type Phase} from '../src/client';
import {ProtocolError,type UUID} from '../src/protocol';
import type {WorkCatalogue,WorkKind,WorkRead} from '../src/work-inspection';
import {workCatalogueFixture,workReadFixture,workText,hash,WC,WI,WR,OTHER} from './work-fixtures';
import {W} from './fixtures';
const context=()=>({id:W,project_dir:'/private/project'});
const tick=async()=>{for(let i=0;i<60;i++)await Promise.resolve();};
const barriers=new Set<()=>void>();
function held<T>(){let resolve!:(v:T)=>void;const promise=new Promise<T>(r=>{resolve=r;});const release=()=>resolve(undefined as T);barriers.add(release);return {promise,resolve(v:T){barriers.delete(release);resolve(v);}};}
interface Call {kind:'inspect'|'read';target:UUID;agent?:WorkKind;item?:UUID;path?:string|null;cancelled:boolean}
class Transport implements WorkTransport {
 phase:Phase='ready';workGeneration=1;calls:Call[]=[];
 inspect:(workspace:UUID,kind:WorkKind)=>Promise<WorkCatalogue>=async(workspace,kind)=>({...workCatalogueFixture(kind),workspace_id:workspace});
 read:(catalogue:UUID,item:UUID,path:string|null)=>Promise<WorkRead>=async(catalogue,item,path)=>({...workReadFixture(path===null?(item===WR?'private rule':workText):`resource: ${path}`,path,item),catalogue_id:catalogue});
 call(call:Call,cancelled?:Promise<void>){this.calls.push(call);void cancelled?.then(()=>{call.cancelled=true;});}
 workInspect(workspace:UUID,kind:WorkKind,cancelled?:Promise<void>){this.call({kind:'inspect',target:workspace,agent:kind,cancelled:false},cancelled);return this.inspect(workspace,kind);}
 workRead(catalogue:UUID,item:UUID,path:string|null,cancelled?:Promise<void>){this.call({kind:'read',target:catalogue,item,path,cancelled:false},cancelled);return this.read(catalogue,item,path);}
}
const owners:WorkClient[]=[];
function fixture(remoteClock=false){const transport=new Transport();let now=1000,changes=0;const owner=new WorkClient(transport,()=>{changes++;},()=>now,remoteClock);owners.push(owner);return {transport,owner,setNow:(v:number)=>{now=v;},changes:()=>changes,async open(){owner.view(context(),true);await tick();expect(owner.catalogue).not.toBeNull();}};}
afterEach(async()=>{const closing=owners.splice(0).map(o=>o.dispose());for(const release of barriers)release();barriers.clear();await Promise.all(closing);vi.useRealTimers();});
describe('one owned current readonly work inspection',()=>{
 it('uses the requested remote catalogue lifetime despite an earlier or later peer clock',async()=>{
  vi.useFakeTimers();
  const f=fixture(true);f.transport.inspect=async()=>({...workCatalogueFixture(),expires_at:50});
  await f.open();expect(f.owner.canRead).toBe(true);expect(f.owner.catalogue?.expires_at).toBe(50);
  f.transport.inspect=async()=>({...workCatalogueFixture(),expires_at:4_000_000_000_000});
  f.owner.refresh();await tick();
  f.setNow(900_999);vi.advanceTimersByTime(899_999);expect(f.owner.canRead).toBe(true);
  f.setNow(901_000);vi.advanceTimersByTime(1);expect(f.owner.canRead).toBe(false);
  expect(f.owner.catalogue).toBeNull();expect(f.owner.stale).toBe(true);expect(f.transport.calls).toHaveLength(2);
 });
 it('loads only on explicit opening with a project and keeps unrelated publications',async()=>{
  const f=fixture();f.owner.view(context(),false);f.owner.view({...context(),project_dir:null},true);await tick();expect(f.transport.calls).toHaveLength(0);expect(f.owner.available).toBe(false);
  f.owner.view(context(),true);await tick();expect(f.transport.calls).toHaveLength(0);expect(f.owner.stale).toBe(true);f.owner.refresh();await tick();expect(f.transport.calls).toHaveLength(1);
  const generation=f.owner.generation;f.owner.observe([context(),{id:OTHER,project_dir:'/other'}]);f.owner.view(context(),true);await tick();expect(f.owner.generation).toBe(generation);expect(f.owner.catalogue?.catalogue_id).toBe(WC);expect(f.transport.calls).toHaveLength(1);
 });
 it('rejects an omitted project rather than using cwd',()=>{const f=fixture();expect(()=>f.owner.view({id:W,cwd:'/inferred'} as unknown as ReturnType<typeof context>,true)).toThrow(ProtocolError);expect(f.transport.calls).toHaveLength(0);});
 it('holds one actual inspection and only the latest queued kind/refresh intent',async()=>{
  const f=fixture(),old=held<WorkCatalogue>();f.transport.inspect=()=>old.promise;f.owner.view(context(),true);await tick();
  for(let i=0;i<20;i++){f.owner.selectKind(i%2?'codex':'claude');f.owner.refresh();}
  f.owner.selectKind('claude');await tick();expect(f.transport.calls).toHaveLength(1);expect(f.transport.calls[0]!.cancelled).toBe(true);
  f.transport.inspect=async(workspace,kind)=>({...workCatalogueFixture(kind),workspace_id:workspace,catalogue_id:OTHER});old.resolve({...workCatalogueFixture(),workspace_id:OTHER});await tick();
  expect(f.transport.calls).toHaveLength(2);expect(f.transport.calls[1]!.agent).toBe('claude');expect(f.owner.catalogue?.catalogue_id).toBe(OTHER);expect(f.owner.problem).toBeNull();
 });
 it('holds one actual selected read and replaces resource intentions without parallel requests',async()=>{
  const f=fixture();await f.open();const old=held<WorkRead>();f.transport.read=()=>old.promise;f.owner.read(WI);await tick();
  for(let i=0;i<20;i++)f.owner.read(WI,`resource${i}.txt`);await tick();expect(f.transport.calls).toHaveLength(2);expect(f.transport.calls[1]!.cancelled).toBe(true);
  f.transport.read=async(c,item,path)=>({...workReadFixture('latest resource',path,item),catalogue_id:c});old.resolve(workReadFixture());
  await vi.waitFor(()=>expect(f.owner.document?.text).toBe('latest resource'));expect(f.transport.calls).toHaveLength(3);expect(f.owner.document?.path).toBe('resource19.txt');
 });
 it('observes project ABA before state coalescing and never auto-loads the returned project',async()=>{
  const f=fixture(),old=held<WorkCatalogue>();f.transport.inspect=()=>old.promise;f.owner.view(context(),true);await tick();const generation=f.owner.generation;
  f.owner.observe([{...context(),project_dir:'/project-b'}]);f.owner.observe([context()]);old.resolve(workCatalogueFixture());await tick();
  expect(f.owner.generation).toBeGreaterThan(generation);expect(f.owner.stale).toBe(true);expect(f.owner.catalogue).toBeNull();expect(f.transport.calls).toHaveLength(1);
  f.transport.inspect=async()=>workCatalogueFixture();f.owner.refresh();await tick();expect(f.owner.catalogue?.catalogue_id).toBe(WC);expect(f.transport.calls).toHaveLength(2);
 });
 it('keeps an in-flight read and catalogue across unrelated workspace publication',async()=>{
  const f=fixture();await f.open();const old=held<WorkRead>();f.transport.read=()=>old.promise;f.owner.read(WI);await tick();const generation=f.owner.generation;
  f.owner.observe([context(),{id:OTHER,project_dir:'/unrelated'}]);old.resolve(workReadFixture());await vi.waitFor(()=>expect(f.owner.document?.text).toBe(workText));
  expect(f.owner.generation).toBe(generation);expect(f.transport.calls).toHaveLength(2);expect(f.owner.stale).toBe(false);
 });
 it('invalidates a read on workspace switch and waits for explicit refresh',async()=>{
  const f=fixture();await f.open();const old=held<WorkRead>();f.transport.read=()=>old.promise;f.owner.read(WI);await tick();f.owner.view({id:OTHER,project_dir:'/new'},true);old.resolve(workReadFixture());await tick();
  expect(f.owner.document).toBeNull();expect(f.owner.catalogue).toBeNull();expect(f.owner.context?.workspace).toBe(OTHER);expect(f.transport.calls).toHaveLength(2);expect(f.owner.stale).toBe(true);
  f.owner.refresh();await tick();expect(f.owner.catalogue?.workspace_id).toBe(OTHER);expect(f.transport.calls).toHaveLength(3);
 });
 it('does not replay on connection loss or recovery even when the project is unchanged',async()=>{
  const f=fixture();await f.open();f.transport.phase='offline';f.transport.workGeneration++;f.owner.view(context(),true);await tick();expect(f.owner.available).toBe(false);expect(f.owner.catalogue).toBeNull();
  f.transport.phase='ready';f.transport.workGeneration++;f.owner.view(context(),true);await tick();expect(f.owner.stale).toBe(true);expect(f.transport.calls).toHaveLength(1);f.owner.refresh();await tick();expect(f.transport.calls).toHaveLength(2);
 });
 it('does not adopt after close and serializes a later explicit reopening behind actual settlement',async()=>{
  const f=fixture(),old=held<WorkCatalogue>();f.transport.inspect=()=>old.promise;f.owner.view(context(),true);await tick();f.owner.view(context(),false);await tick();expect(f.transport.calls[0]!.cancelled).toBe(true);expect(f.owner.catalogue).toBeNull();
  f.owner.view(context(),true);f.transport.inspect=async()=>({...workCatalogueFixture(),catalogue_id:OTHER});await tick();expect(f.transport.calls).toHaveLength(1);old.resolve(workCatalogueFixture());await tick();expect(f.owner.catalogue?.catalogue_id).toBe(OTHER);expect(f.transport.calls).toHaveLength(2);
 });
 it('dispose retains an unsettled actual promise and forbids any later IO/adoption',async()=>{
  const f=fixture(),old=held<WorkCatalogue>();f.transport.inspect=()=>old.promise;f.owner.view(context(),true);await tick();let finished=false;const closing=f.owner.dispose().then(()=>{finished=true;});await tick();expect(finished).toBe(false);expect(f.transport.calls[0]!.cancelled).toBe(true);
  f.owner.view(context(),true);f.owner.observe([context()]);f.owner.selectKind('claude');expect(()=>f.owner.refresh()).toThrow(OperationError);old.resolve(workCatalogueFixture());await closing;expect(f.owner.catalogue).toBeNull();expect(f.transport.calls).toHaveLength(1);expect(await f.owner.dispose()).toBeUndefined();
 });
 it('expires the visible catalogue without polling or automatic reinspection',async()=>{
  vi.useFakeTimers();const f=fixture();f.transport.inspect=async()=>({...workCatalogueFixture(),expires_at:1100});await f.open();expect(f.owner.canRead).toBe(true);
  f.setNow(1101);vi.advanceTimersByTime(101);await tick();expect(f.owner.stale).toBe(true);expect(f.owner.catalogue).toBeNull();expect(f.owner.problem).toBe('work_not_found');expect(f.transport.calls).toHaveLength(1);
  f.transport.inspect=async()=>({...workCatalogueFixture(),expires_at:1200});f.owner.refresh();await tick();expect(f.owner.canRead).toBe(true);expect(f.transport.calls).toHaveLength(2);await f.owner.dispose();expect(vi.getTimerCount()).toBe(0);
 });
 it('rejects a selected read whose snapshot expires while actual HTTP is pending',async()=>{
  const f=fixture();f.transport.inspect=async()=>({...workCatalogueFixture(),expires_at:2000});await f.open();const old=held<WorkRead>();f.transport.read=()=>old.promise;f.owner.read(WI);await tick();f.setNow(2001);old.resolve(workReadFixture());
  await vi.waitFor(()=>expect(f.owner.waiting).toBe(false));expect(f.owner.problem).toBe('work_not_found');expect(f.owner.document).toBeNull();expect(f.owner.catalogue).toBeNull();expect(f.owner.stale).toBe(true);expect(f.transport.calls).toHaveLength(2);
 });
 it('rejects an already expired inspection and exposes no successful catalogue',async()=>{const f=fixture();f.transport.inspect=async()=>({...workCatalogueFixture(),expires_at:1000});f.owner.view(context(),true);await tick();expect(f.owner.catalogue).toBeNull();expect(f.owner.problem).toBe('work_not_found');expect(f.owner.stale).toBe(true);expect(f.transport.calls).toHaveLength(1);});
 it('discards changed snapshots and sanitizes other read errors without keeping old text current',async()=>{
  const f=fixture();await f.open();f.owner.read(WI);await vi.waitFor(()=>expect(f.owner.document?.text).toBe(workText));f.transport.read=async()=>{throw new OperationError('work_changed');};f.owner.read(WI);await tick();expect(f.owner.document).toBeNull();expect(f.owner.catalogue).toBeNull();expect(f.owner.problem).toBe('work_changed');expect(f.owner.stale).toBe(true);
  f.owner.refresh();await tick();f.transport.read=async()=>{throw new Error('/private/secret arbitrary exception');};f.owner.read(WI);await tick();expect(f.owner.document).toBeNull();expect(f.owner.problem).toBe('unavailable');expect(f.owner.catalogue).not.toBeNull();
 });
 it.each(['workspace','kind'] as const)('rejects an inspect response correlated to a different %s',async(field)=>{
  const f=fixture();f.transport.inspect=async()=>({...workCatalogueFixture(),...(field==='workspace'?{workspace_id:OTHER}:{kind:'claude' as const})});f.owner.view(context(),true);await tick();expect(f.owner.catalogue).toBeNull();expect(f.owner.problem).toBe('protocol_error');
 });
 it.each(['catalogue','item','path','hash','metadata-version'] as const)('rejects selected body correlation or integrity error: %s',async(field)=>{
  const f=fixture();await f.open();f.transport.read=async()=>({...workReadFixture(),...(field==='catalogue'?{catalogue_id:OTHER}:field==='item'?{item_id:WR}:field==='path'?{path:'different.txt'}:field==='hash'?{text:'forged bytes'}:{text:'new metadata',version:hash('new metadata')})});
  f.owner.read(WI);await vi.waitFor(()=>expect(f.owner.waiting).toBe(false));expect(f.owner.problem).toBe('protocol_error');expect(f.owner.document).toBeNull();
 });
 it('rejects unlisted items and rule resources before transport and back discards a delayed body',async()=>{
  const f=fixture();await f.open();expect(()=>f.owner.read(OTHER)).toThrow(ProtocolError);expect(()=>f.owner.read(WR,'resource.txt')).toThrow(ProtocolError);expect(f.transport.calls).toHaveLength(1);
  const old=held<WorkRead>();f.transport.read=()=>old.promise;f.owner.read(WI);await tick();f.owner.back();old.resolve(workReadFixture());await tick();expect(f.owner.item).toBeNull();expect(f.owner.document).toBeNull();expect(f.owner.catalogue).not.toBeNull();expect(f.transport.calls).toHaveLength(2);
 });
});
