import { expect, it, vi } from 'vitest';
import type { Client } from '../src/client';
import { OperationError } from '../src/client';
import { NativeGraph } from './native-graph';
import { C, P, R } from '../tests/fixtures';

function fixture() {
  let revision=2, used=1, connection=true, revisionCallback:(value:any)=>void=()=>{}, runsCallback:(value:any)=>void=()=>{};
  const links=()=>({revision,paused:false,links:[{id:C,from:P,to:R,rule:{kind:'supervise'},limit:10,paused:false,used,user_paused:false,limit_reached:false}]});
  const patch=vi.fn(async (_current:()=>boolean,value?:{base_revision:number;operations:unknown[]},sent?:()=>void)=>{
    if(!value)return links();sent?.();revision++;return links();
  });
  const emit=vi.fn(),gap=vi.fn();
  const client={localManagementConnection:()=>()=>connection,
    localGraphArrangement:async()=>({revision,positions:new Map([[P,{pane_id:P,x:10,y:20}],[R,{pane_id:R,x:230,y:20}]]),workspaces:[],frames:new Map(),worktreeFrames:[],unplaced:new Set()}),
    graphRemoteObservations:async()=>[],graphRemoteCatalog:async()=>({machines:[]}),graphLinkSettings:patch,localGraphForkOrigins:async()=>({revision,origins:[{source_pane_id:P,child_pane_id:R}]}),
    watchGraphRevision:(_current:()=>boolean,callback:(value:any)=>void)=>{revisionCallback=callback;return()=>{};},
    watchGraphRuns:(_current:()=>boolean,callback:(value:any)=>void)=>{runsCallback=callback;return()=>{};},
    graphAllHistory:async()=>[{link:C,run:{result:'failed',atMs:100,reason:'write_unknown'}}]} as unknown as Client;
  return {graph:new NativeGraph(client,emit,gap),patch,emit,gap,refund:()=>{used=0;},fired:()=>runsCallback({kind:'fired',link:C,run:{result:'sent',atMs:100,preview:'ok'}}),
    revision:()=>revisionCallback({kind:'current',revision}),disconnect:()=>{connection=false;}};
}
it('projects the same actual revision, origins and count; refreshes same-revision refunds',async()=>{
  const f=fixture();f.graph.start();const first=await f.graph.read();
  expect(first.rev).toBe(2);expect(first.nodes.find(n=>n.key===`local:${R}`)?.forkedFrom).toBe(`local:${P}`);
  expect(first.links[0]?.count).toBe(1);
  f.refund();f.fired();await vi.waitFor(()=>expect(f.emit).toHaveBeenCalledWith(expect.objectContaining({event:'graph.changed',data:expect.objectContaining({graph:expect.objectContaining({links:[expect.objectContaining({count:0})]})})})));
  expect((await f.graph.history()).runs[0]?.reason).toBe('write_unknown');f.graph.stop();
});
it('sends mixed move and edit in one patch and rejects stale base',async()=>{
  const f=fixture();await f.graph.read();
  await f.graph.update(2,[{op:'move_node',key:`local:${P}`,x:50,y:60},{op:'update_link',id:C,limit:9}]);
  const writes=f.patch.mock.calls.filter(call=>call[1]);expect(writes).toHaveLength(1);
  expect(writes[0]?.[1]).toMatchObject({base_revision:2,operations:[{op:'move_node',pane_id:P,x:50,y:60},{op:'edit',id:C,limit:9,rule:{kind:'supervise'}}]});
  await expect(f.graph.update(2,[{op:'remove_link',id:C}])).rejects.toMatchObject({code:'rev_conflict'});
  f.graph.stop();
});
it('returns unknown after a sent update loses its connection and never retries',async()=>{
  const f=fixture();await f.graph.read();
  f.patch.mockImplementationOnce(async (_current,value,sent)=>{expect(value).toBeTruthy();sent?.();throw new OperationError('outcome_unknown');});
  await expect(f.graph.update(2,[{op:'remove_link',id:C}])).rejects.toMatchObject({code:'outcome_unknown'});
  expect(f.patch.mock.calls.filter(call=>call[1])).toHaveLength(1);f.graph.stop();
});
it('retries mismatched revision reads and fences an old connection after disposal',async()=>{
  let attempt=0, release!:(value:unknown)=>void;
  const held=new Promise<unknown>(resolve=>{release=resolve;});
  const client={localManagementConnection:()=>()=>true,
    localGraphArrangement:async()=>({revision:++attempt===1?1:2,positions:new Map(),workspaces:[],frames:new Map(),worktreeFrames:[],unplaced:new Set()}),
    graphLinkSettings:async()=>({revision:2,paused:false,links:[]}),localGraphForkOrigins:async()=>({revision:2,origins:[]})} as unknown as Client;
  const graph=new NativeGraph(client,()=>{},()=>{});
  expect((await graph.read()).rev).toBe(2);expect(attempt).toBe(2);
  vi.spyOn(client,'localGraphArrangement').mockImplementationOnce(()=>held as ReturnType<Client['localGraphArrangement']>);
  const old=graph.read();graph.stop();
  release({revision:2,positions:new Map(),workspaces:[],frames:new Map(),worktreeFrames:[],unplaced:new Set()});
  await expect(old).rejects.toMatchObject({code:'stale_connection'});
});

it('settles the first consistent read while a notification-triggered readback is still pending',async()=>{
  let releaseFirst!:()=>void, releaseNext!:()=>void, enteredNext!:()=>void;
  const firstBarrier=new Promise<void>(resolve=>{releaseFirst=resolve;});
  const nextBarrier=new Promise<void>(resolve=>{releaseNext=resolve;});
  const nextStarted=new Promise<void>(resolve=>{enteredNext=resolve;});
  let calls=0, fired:(value:any)=>void=()=>{};
  const arrangement={revision:2,positions:new Map(),workspaces:[],frames:new Map(),worktreeFrames:[],unplaced:new Set()};
  const client={localManagementConnection:()=>()=>true,
    localGraphArrangement:async()=>{if(++calls===1)await firstBarrier;else{enteredNext();await nextBarrier;}return arrangement;},
    graphLinkSettings:async()=>({revision:2,paused:false,links:[]}),localGraphForkOrigins:async()=>({revision:2,origins:[]}),
    watchGraphRevision:()=>()=>{},watchGraphRuns:(_current:()=>boolean,callback:(value:any)=>void)=>{fired=callback;return()=>{};}} as unknown as Client;
  const graph=new NativeGraph(client,()=>{},()=>{});graph.start();
  let settled=false;
  const first=graph.read();void first.then(()=>{settled=true;},()=>{});
  try {
    fired({kind:'fired',link:C,run:{result:'sent',atMs:100,preview:'ok'}});
    releaseFirst();await nextStarted;
    await vi.waitFor(()=>expect(settled).toBe(true),{timeout:200,interval:10});
    expect((await first).rev).toBe(2);
  } finally { graph.stop();releaseFirst();releaseNext();await first.catch(()=>{}); }
});

it('reads again after a sent patch even when a pre-write read was already in flight',async()=>{
  let rev=2, originCalls=0, release!:()=>void, entered!:()=>void;
  const barrier=new Promise<void>(resolve=>{release=resolve;}), started=new Promise<void>(resolve=>{entered=resolve;});
  const client={localManagementConnection:()=>()=>true,
    localGraphArrangement:async()=>({revision:rev,positions:new Map(),workspaces:[],frames:new Map(),worktreeFrames:[],unplaced:new Set()}),
    graphLinkSettings:async (_current:()=>boolean,patch?:unknown,sent?:()=>void)=>{if(patch){sent?.();rev=3;}return {revision:rev,paused:false,links:[]};},
    localGraphForkOrigins:async()=>{const observed=rev;if(++originCalls===2){entered();await barrier;}return {revision:observed,origins:[]};}} as unknown as Client;
  const graph=new NativeGraph(client,()=>{},()=>{});await graph.read();
  const old=graph.read();await started;
  const saved=graph.update(2,[{op:'move_node',key:`local:${P}`,x:10,y:20}]);
  release();expect((await old).rev).toBe(2);expect((await saved).rev).toBe(3);
  expect(originCalls).toBeGreaterThanOrEqual(3);graph.stop();
});
