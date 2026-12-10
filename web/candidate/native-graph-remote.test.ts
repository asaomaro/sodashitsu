import {expect,it} from 'vitest';
import {graphEndpoint,graphWireEndpoint,graphLinks} from '../src/graph-links';
const machine='10000000-0000-4000-8000-000000000001',pane='20000000-0000-4000-8000-000000000002',other='30000000-0000-4000-8000-000000000003';
it('decodes remote identity without confusing same pane on another profile',()=>{
 const one={machine_id:machine,pane_id:pane},two={machine_id:other,pane_id:pane};
 expect(graphEndpoint(one)).not.toBe(graphEndpoint(two));expect(graphWireEndpoint(graphEndpoint(one))).toEqual(one);
 expect(graphEndpoint(pane)).toBe(pane);expect(graphWireEndpoint(pane)).toBe(pane);
 for(const value of [{...one,extra:true},{machine_id:'local',pane_id:pane},`${machine}:${pane}`])expect(()=>graphEndpoint(value)).toThrow();
});
it('rejects duplicate or malformed remote nodes while preserving legacy empty settings',()=>{
 const key={machine_id:machine,pane_id:pane},base={revision:1,paused:false,links:[]};
 expect(graphLinks(base).remote_nodes).toBeUndefined();
 expect(graphLinks({...base,remote_nodes:[{key,x:1,y:2}]}).remote_nodes).toEqual([{key:`${machine}:${pane}`,x:1,y:2}]);
 expect(()=>graphLinks({...base,remote_nodes:[{key,x:1,y:2},{key,x:3,y:4}]})).toThrow();
 expect(()=>graphLinks({...base,remote_nodes:[{key,x:Infinity,y:0}]})).toThrow();
});

import {NativeGraph} from './native-graph';
import type {Client} from '../src/client';
import {vi} from 'vitest';
it('projects remote positions and sends checked typed endpoint operations',async()=>{
 let rev=1;const patch=vi.fn(async (_current:()=>boolean,value?:{operations:unknown[]},sent?:()=>void)=>{if(value){sent?.();rev++;}return {revision:rev,paused:false,links:[],remote_nodes:[{key:`${machine}:${pane}`,x:12,y:24}]};});
 const client={localManagementConnection:()=>()=>true,graphLinkSettings:patch,localGraphArrangement:async()=>({revision:rev,positions:new Map()}),localGraphForkOrigins:async()=>({revision:rev,origins:[]})} as unknown as Client;
 const graph=new NativeGraph(client,()=>{},()=>{});expect((await graph.read()).nodes).toEqual([{key:`${machine}:${pane}`,x:12,y:24}]);
 await graph.update(1,[{op:'move_node',key:`${machine}:${pane}`,x:5,y:6}]);
 expect(patch.mock.calls.find(row=>row[1])?.[1]).toMatchObject({operations:[{op:'move_remote_node',key:{machine_id:machine,pane_id:pane},x:5,y:6}]});
 await graph.update(2,[{op:'add_link',kind:'approval',from:`local:${other}`,to:`${machine}:${pane}`,approval:{mode:'delegate',lines:2}}]);
 expect(patch.mock.calls.filter(row=>row[1]).at(-1)![1]).toMatchObject({operations:[{op:'add',from:other,to:{machine_id:machine,pane_id:pane},rule:{kind:'approval',mode:'delegate',output_lines:2}}]});
});
it('retires an older catalog result when a new invalidation arrives',async()=>{
 let callback!:(update:{kind:'current'}|{kind:'catalog_changed';scope:'catalog'|'observations'})=>void,first!:(value:unknown)=>void,second!:(value:unknown)=>void;
 const seen=vi.fn();let calls=0;
 const client={localManagementConnection:()=>()=>true,watchGraphRevision:(_current:unknown,cb:typeof callback)=>{callback=cb;return()=>{}},watchGraphRuns:()=>()=>{},graphRemoteObservations:async()=>[],graphRemoteCatalog:()=>new Promise(resolve=>{if(++calls===1)first=resolve;else second=resolve;}),localGraphArrangement:async()=>({revision:1,positions:new Map()}),graphLinkSettings:async()=>({revision:1,paused:false,links:[]}),localGraphForkOrigins:async()=>({revision:1,origins:[]})} as unknown as Client;
 const graph=new NativeGraph(client,()=>{},()=>{},seen);graph.start();callback({kind:'current'});callback({kind:'catalog_changed',scope:'catalog'});
 first({machines:[{machine_id:machine,label:'old',available:false,truncated:false,panes:[]}]});await vi.waitFor(()=>expect(calls).toBe(2));second({machines:[]});await Promise.resolve();
 expect(seen.mock.calls.some(row=>row[0]?.machines?.[0]?.label==='old')).toBe(false);graph.stop();
});

import {graphRemoteCatalog} from '../src/graph-remote-catalog';
it('keeps unavailable catalogs empty and validates machine-scoped pane identities',()=>{
 const remote={machine_id:machine,label:'B',available:true,truncated:false,panes:[{workspace_id:other,workspace_label:'work',tab_id:other,tab_label:'tab',pane_id:pane,label:'pane',agent:null}]};
 expect(graphRemoteCatalog({machines:[remote]}).machines[0]?.panes[0]?.workspace_label).toBe('work');
 expect(()=>graphRemoteCatalog({machines:[{...remote,available:false}]})).toThrow();
 expect(()=>graphRemoteCatalog({machines:[remote,remote]})).toThrow();
 expect(()=>graphRemoteCatalog({machines:[{...remote,panes:[remote.panes[0],remote.panes[0]]}]})).toThrow();
});

import {createPinia,setActivePinia} from 'pinia';
import {useGraphStore} from '../adopted/packages/web/src/store/graph';
import {useSeenStore} from '../adopted/packages/web/src/store/seen';
it('reports unavailable, missing and live remote nodes from the A catalog',()=>{
 setActivePinia(createPinia());const graph=useGraphStore(),key=`${machine}:${pane}` as const;
 expect(graph.nodeInfo(key).exists).toBeNull();
 graph.setRemoteCatalog({machines:[{machine_id:machine,label:'B',available:false,truncated:false,panes:[]}]});expect(graph.nodeInfo(key).exists).toBeNull();
 graph.setRemoteCatalog({machines:[{machine_id:machine,label:'B',available:true,truncated:false,panes:[]}]});expect(graph.nodeInfo(key).exists).toBe(false);
 graph.setRemoteCatalog({machines:[{machine_id:machine,label:'B',available:true,truncated:false,panes:[{workspace_id:other,workspace_label:'work',tab_id:other,tab_label:'tab',pane_id:pane,label:'named',agent:null}]}]});
 expect(graph.nodeInfo(key)).toMatchObject({exists:true,name:'named',location:{workspaceId:other,tabId:other},agent:null,state:null});
 graph.retire();expect(graph.nodeInfo(key).exists).toBeNull();
});

import {graphRemoteObservations} from '../src/graph-remote-catalog';
it('uses real display sequence for done and never invents seen or since',()=>{
 setActivePinia(createPinia());const graph=useGraphStore(),key=`${machine}:${pane}` as const;
 const sample={run_id:other,id:other,kind:'claude' as const,state:'idle' as const,completed:99,remaining_ms:500,display:{since_ms:123,completion_seq:4,seen_seq:3}};
 graph.setRemoteCatalog({machines:[{machine_id:machine,label:'B',available:true,truncated:false,panes:[{workspace_id:other,workspace_label:'w',tab_id:other,tab_label:'t',pane_id:pane,label:'named',agent:sample}]}]});
 const seen=useSeenStore();seen.setScope(machine);seen.markSeen(other,99);
 const info=graph.nodeInfo(key);expect(info.state).toBe('done');expect(info.agent).toMatchObject({instanceId:other,kind:'claude'});
 expect(info.agent).not.toHaveProperty('since');expect(info.agent).not.toHaveProperty('completionSeq');
 graph.setRemoteCatalog({machines:[{machine_id:machine,label:'B',available:true,truncated:true,panes:[]}]});expect(graph.nodeInfo(key).exists).toBeNull();
});
it('validates observation identity, bounded freshness and display seen sequence',()=>{
 const row={machine_id:machine,workspace_id:other,tab_id:other,pane_id:pane,agent:{run_id:other,id:other,kind:'codex',state:'working',completed:4,remaining_ms:120,display:null}};
 expect(graphRemoteObservations({observations:[row]})[0]?.agent.state).toBe('working');
 expect(()=>graphRemoteObservations({observations:[row,row]})).toThrow();
 expect(()=>graphRemoteObservations({observations:[{...row,agent:{...row.agent,remaining_ms:5001}}]})).toThrow();
 expect(()=>graphRemoteObservations({observations:[{...row,agent:{...row.agent,display:{since_ms:1,completion_seq:1,seen_seq:2}}}]})).toThrow();
});
it('expires a remote observation at request-start deadline without fabricating since',async()=>{
 vi.useFakeTimers();
 try {
  let changed!:(update:{kind:'current'})=>void;const seen=vi.fn();
  const paneRow={workspace_id:other,workspace_label:'w',tab_id:other,tab_label:'t',pane_id:pane,label:'p',agent:null};
  const sample={machine_id:machine,workspace_id:other,tab_id:other,pane_id:pane,agent:{run_id:other,id:other,kind:'codex',state:'working',completed:3,remaining_ms:100,display:null}};
  const client={localManagementConnection:()=>()=>true,watchGraphRevision:(_c:unknown,cb:typeof changed)=>{changed=cb;return()=>{}},watchGraphRuns:()=>()=>{},graphRemoteCatalog:async()=>({machines:[{machine_id:machine,label:'B',available:true,truncated:false,panes:[paneRow]}]}),graphRemoteObservations:async()=>[sample],localGraphArrangement:async()=>({revision:1,positions:new Map()}),graphLinkSettings:async()=>({revision:1,paused:false,links:[],remote_nodes:[{key:`${machine}:${pane}`,x:1,y:2}]}),localGraphForkOrigins:async()=>({revision:1,origins:[]})} as unknown as Client;
  const graph=new NativeGraph(client,()=>{},()=>{},seen);await graph.read();graph.start();changed({kind:'current'});
  for(let i=0;i<12;i++)await Promise.resolve();
  expect(seen.mock.calls.at(-1)?.[0]?.machines[0].panes[0].agent?.id).toBe(other);
  await vi.advanceTimersByTimeAsync(101);expect(seen.mock.calls.at(-1)?.[0]?.machines[0].panes[0].agent).toBeNull();graph.stop();
 } finally {vi.useRealTimers();}
});

import {nodeText} from '../adopted/packages/web/src/components/graph/nodeText';
it('renders a remote missing observation as unknown, not as a shell',()=>{
 setActivePinia(createPinia());const graph=useGraphStore(),key=`${machine}:${pane}` as const;
 graph.setRemoteCatalog({machines:[{machine_id:machine,label:'B',available:true,truncated:false,panes:[{workspace_id:other,workspace_label:'w',tab_id:other,tab_label:'t',pane_id:pane,label:'p',agent:null}]}]});
 expect(nodeText(graph.nodeInfo(key)).kind).toBe('状態不明');
});
it('applies an in-flight soft catalog read before one coalesced refresh',async()=>{
 let changed!:(update:{kind:'current'}|{kind:'catalog_changed';scope:'catalog_refresh'})=>void;
 const pending:((v:unknown)=>void)[]=[];const publish=vi.fn();
 const client={localManagementConnection:()=>()=>true,watchGraphRevision:(_c:unknown,cb:typeof changed)=>{changed=cb;return()=>{}},watchGraphRuns:()=>()=>{},graphRemoteCatalog:()=>new Promise(resolve=>pending.push(resolve)),graphRemoteObservations:async()=>[],localGraphArrangement:async()=>({revision:1,positions:new Map()}),graphLinkSettings:async()=>({revision:1,paused:false,links:[]}),localGraphForkOrigins:async()=>({revision:1,origins:[]})} as unknown as Client;
 const graph=new NativeGraph(client,()=>{},()=>{},publish);graph.start();changed({kind:'current'});changed({kind:'catalog_changed',scope:'catalog_refresh'});changed({kind:'catalog_changed',scope:'catalog_refresh'});
 expect(pending).toHaveLength(1);pending[0]!({machines:[]});await vi.waitFor(()=>expect(pending).toHaveLength(2));
 expect(publish).toHaveBeenCalledWith({machines:[]});pending[1]!({machines:[]});graph.stop();
});
it('does not poll remote observations before a remote node is registered',async()=>{
 let revision=1,enabled=false,changed!:(update:{kind:'current'}|{kind:'catalog_changed';scope:'observations'})=>void;
 const observations=vi.fn(async()=>[]);
 const client={localManagementConnection:()=>()=>true,watchGraphRevision:(_c:unknown,cb:typeof changed)=>{changed=cb;return()=>{}},watchGraphRuns:()=>()=>{},graphRemoteCatalog:async()=>({machines:[]}),graphRemoteObservations:observations,localGraphArrangement:async()=>({revision,positions:new Map()}),graphLinkSettings:async()=>({revision,paused:false,links:[],remote_nodes:enabled?[{key:`${machine}:${pane}`,x:1,y:2}]:[]}),localGraphForkOrigins:async()=>({revision,origins:[]})} as unknown as Client;
 const graph=new NativeGraph(client,()=>{},()=>{});graph.start();changed({kind:'current'});await graph.read();
 changed({kind:'catalog_changed',scope:'observations'});await Promise.resolve();expect(observations).not.toHaveBeenCalled();
 enabled=true;revision++;await graph.read();await vi.waitFor(()=>expect(observations).toHaveBeenCalledOnce());graph.stop();
});
it('never republishes an old agent after a hard identity invalidation',async()=>{
 let changed!:(update:{kind:'current'}|{kind:'catalog_changed';scope:'catalog'})=>void;
 const pending:((value:unknown)=>void)[]=[];const published=vi.fn();
 const paneRow={workspace_id:other,workspace_label:'w',tab_id:other,tab_label:'t',pane_id:pane,label:'p',agent:null};
 const old={machine_id:machine,workspace_id:other,tab_id:other,pane_id:pane,agent:{run_id:other,id:other,kind:'codex',state:'working',completed:1,remaining_ms:4000,display:null}};
 const next={...old,agent:{...old.agent,id:machine,state:'idle'}};
 const client={localManagementConnection:()=>()=>true,watchGraphRevision:(_c:unknown,cb:typeof changed)=>{changed=cb;return()=>{}},watchGraphRuns:()=>()=>{},graphRemoteCatalog:async()=>({machines:[{machine_id:machine,label:'B',available:true,truncated:false,panes:[paneRow]}]}),graphRemoteObservations:()=>new Promise(resolve=>pending.push(resolve)),localGraphArrangement:async()=>({revision:1,positions:new Map()}),graphLinkSettings:async()=>({revision:1,paused:false,links:[],remote_nodes:[{key:`${machine}:${pane}`,x:1,y:2}]}),localGraphForkOrigins:async()=>({revision:1,origins:[]})} as unknown as Client;
 const graph=new NativeGraph(client,()=>{},()=>{},published);graph.start();changed({kind:'current'});await graph.read();await vi.waitFor(()=>expect(pending.length).toBeGreaterThan(0));
 changed({kind:'catalog_changed',scope:'catalog'});pending[0]!([old]);await vi.waitFor(()=>expect(pending.length).toBeGreaterThan(1));
 pending[1]!([next]);await vi.waitFor(()=>expect(published.mock.calls.some(([v])=>v?.machines?.[0]?.panes?.[0]?.agent?.id===machine)).toBe(true));
 expect(published.mock.calls.some(([v])=>v?.machines?.[0]?.panes?.[0]?.agent?.id===other)).toBe(false);graph.stop();
});

it('sends remote-pair triggers, supervision and approval notices with scoped endpoints',async()=>{
 let rev=1;const patch=vi.fn(async (_current:()=>boolean,value?:{operations:unknown[]},sent?:()=>void)=>{if(value){sent?.();rev++;}return {revision:rev,paused:false,links:[],remote_nodes:[]};});
 const client={localManagementConnection:()=>()=>true,graphLinkSettings:patch,localGraphArrangement:async()=>({revision:rev,positions:new Map()}),localGraphForkOrigins:async()=>({revision:rev,origins:[]})} as unknown as Client;
 const graph=new NativeGraph(client,()=>{},()=>{});await graph.read();
 const from=`${machine}:${pane}` as const;
 for(const [to,on] of [[`${machine}:${other}`,'done'],[`${other}:${pane}`,'blocked']] as const) {
  await graph.update(rev,[{op:'add_link',kind:'trigger',from,to,trigger:{on,prompt:'go',output:null,whenBusy:'wait'}}]);
 }
 const calls=patch.mock.calls.filter(row=>row[1]);
 expect(calls).toHaveLength(2);
 expect(calls[0]![1]).toMatchObject({operations:[{op:'add',from:{machine_id:machine,pane_id:pane},to:{machine_id:machine,pane_id:other},rule:{kind:'trigger',on:'done'}}]});
 expect(calls[1]![1]).toMatchObject({operations:[{op:'add',from:{machine_id:machine,pane_id:pane},to:{machine_id:other,pane_id:pane},rule:{kind:'trigger',on:'blocked'}}]});
 for(const [source,to,expectedFrom,expectedTo] of [
  [from,`${machine}:${other}`,{machine_id:machine,pane_id:pane},{machine_id:machine,pane_id:other}],
  [from,`${other}:${pane}`,{machine_id:machine,pane_id:pane},{machine_id:other,pane_id:pane}],
  [`local:${other}`,from,other,{machine_id:machine,pane_id:pane}],
  [from,`local:${other}`,{machine_id:machine,pane_id:pane},other],
 ] as const) {
  await graph.update(rev,[{op:'add_link',kind:'supervise',from:source,to}]);
  expect(patch.mock.calls.filter(row=>row[1]).at(-1)![1]).toMatchObject({operations:[{op:'add',from:expectedFrom,to:expectedTo,rule:{kind:'supervise'}}]});
 }
 for(const [source,to,expectedFrom,expectedTo] of [
  [from,`${machine}:${other}`,{machine_id:machine,pane_id:pane},{machine_id:machine,pane_id:other}],
  [from,`${other}:${pane}`,{machine_id:machine,pane_id:pane},{machine_id:other,pane_id:pane}],
  [`local:${other}`,from,other,{machine_id:machine,pane_id:pane}],
  [from,`local:${other}`,{machine_id:machine,pane_id:pane},other],
 ] as const) {
  await graph.update(rev,[{op:'add_link',kind:'approval',from:source,to,approval:{mode:'notify',lines:13},limit:7}]);
  expect(patch.mock.calls.filter(row=>row[1]).at(-1)![1]).toEqual({base_revision:rev-1,operations:[{op:'add',from:expectedFrom,to:expectedTo,rule:{kind:'approval',mode:'notify',output_lines:13},limit:7}]});
  await graph.update(rev,[{op:'add_link',kind:'approval',from:source,to,approval:{mode:'delegate',lines:13}}]);
  expect(patch.mock.calls.filter(row=>row[1]).at(-1)![1]).toMatchObject({operations:[{op:'add',from:expectedFrom,to:expectedTo,rule:{kind:'approval',mode:'delegate',output_lines:13}}]});
 }
 expect(patch.mock.calls.filter(row=>row[1])).toHaveLength(14);
});

it('edits remote approval notices and delegate rules',async()=>{
 const linkId='40000000-0000-4000-8000-000000000004';
 for(const to of [`${machine}:${other}`,`${other}:${pane}`] as const){
  let rev=1;
  const link={id:linkId,from:`${machine}:${pane}`,to,limit:10,paused:false,used:0,user_paused:false,limit_reached:false,rule:{kind:'approval' as const,mode:'notify' as const,output_lines:2}};
  const patch=vi.fn(async (_current:()=>boolean,value?:{operations:unknown[]},sent?:()=>void)=>{if(value){sent?.();rev++;}return {revision:rev,paused:false,links:[link],remote_nodes:[]};});
  const client={localManagementConnection:()=>()=>true,graphLinkSettings:patch,localGraphArrangement:async()=>({revision:rev,positions:new Map()}),localGraphForkOrigins:async()=>({revision:rev,origins:[]})} as unknown as Client;
  const graph=new NativeGraph(client,()=>{},()=>{});await graph.read();
  await graph.update(rev,[{op:'update_link',id:linkId,approval:{mode:'notify',lines:17},limit:9}]);
  expect(patch.mock.calls.filter(row=>row[1])[0]![1]).toEqual({base_revision:1,operations:[{op:'edit',id:linkId,rule:{kind:'approval',mode:'notify',output_lines:17},limit:9}]});
  await graph.update(rev,[{op:'update_link',id:linkId,approval:{mode:'delegate',lines:17}}]);
  expect(patch.mock.calls.filter(row=>row[1])[1]![1]).toMatchObject({operations:[{op:'edit',id:linkId,rule:{kind:'approval',mode:'delegate',output_lines:17}}]});
 }
});

it('preserves local and remote delegate on a limit-only edit',async()=>{
 const linkId='40000000-0000-4000-8000-000000000004';
 for(const remote of [false,true]){
  let rev=1;
  const link={id:linkId,from:remote?`${machine}:${pane}`:pane,to:other,limit:10,paused:false,used:0,user_paused:false,limit_reached:false,rule:{kind:'approval' as const,mode:'delegate' as const,output_lines:2}};
  const patch=vi.fn(async (_current:()=>boolean,value?:{operations:unknown[]},sent?:()=>void)=>{if(value){sent?.();rev++;}return {revision:rev,paused:false,links:[link],remote_nodes:[]};});
  const client={localManagementConnection:()=>()=>true,graphLinkSettings:patch,localGraphArrangement:async()=>({revision:rev,positions:new Map()}),localGraphForkOrigins:async()=>({revision:rev,origins:[]})} as unknown as Client;
  const graph=new NativeGraph(client,()=>{},()=>{});await graph.read();
  await graph.update(rev,[{op:'update_link',id:linkId,limit:9}]);
  expect(patch.mock.calls.filter(row=>row[1])[0]![1]).toMatchObject({operations:[{op:'edit',rule:{kind:'approval',mode:'delegate',output_lines:2},limit:9}]});
  if(!remote){
   await graph.update(rev,[{op:'add_link',kind:'approval',from:`local:${pane}`,to:`local:${other}`,approval:{mode:'delegate',lines:4}}]);
   expect(patch.mock.calls.filter(row=>row[1])[1]![1]).toMatchObject({operations:[{op:'add',rule:{kind:'approval',mode:'delegate',output_lines:4}}]});
  }
 }
});

it('edits a remote supervision rule',async()=>{
 const linkId='40000000-0000-4000-8000-000000000004';
 const base={id:linkId,from:`${machine}:${pane}`,to:`${other}:${pane}`,limit:10,paused:false,used:0,user_paused:false,limit_reached:false};
 for(const kind of ['supervise'] as const){
  let rev=1;
  const rule=kind==='supervise'?{kind:'supervise' as const}:{kind:'approval' as const,mode:'notify' as const,output_lines:2};
  const patch=vi.fn(async (_current:()=>boolean,value?:{operations:unknown[]},sent?:()=>void)=>{if(value){sent?.();rev++;}return {revision:rev,paused:false,links:[{...base,rule}],remote_nodes:[]};});
  const client={localManagementConnection:()=>()=>true,graphLinkSettings:patch,localGraphArrangement:async()=>({revision:rev,positions:new Map()}),localGraphForkOrigins:async()=>({revision:rev,origins:[]})} as unknown as Client;
  const graph=new NativeGraph(client,()=>{},()=>{});await graph.read();
  if(kind==='supervise'){
   await graph.update(rev,[{op:'update_link',id:linkId,limit:9}]);
   expect(patch.mock.calls.filter(row=>row[1])[0]![1]).toMatchObject({operations:[{op:'edit',id:linkId,rule:{kind:'supervise'},limit:9}]});
  }else{
   await expect(graph.update(rev,[{op:'update_link',id:linkId,limit:9}])).rejects.toMatchObject({code:'unavailable'});
   expect(patch.mock.calls.filter(row=>row[1])).toHaveLength(0);
  }
 }
});


import {nodeKey, parseNodeKey, sameNodeMachine} from '../adopted/packages/client-core/src/graph/nodeKey';
import {GraphNodeSchema} from '../adopted/packages/protocol/src/graph';
it('parses native machine UUID node keys and rejects the old 32-hex machine form',()=>{
 const key=nodeKey(machine,pane),local=nodeKey('local',pane),old=`${machine.replaceAll('-', '')}:${pane}`;
 expect(parseNodeKey(key)).toEqual({machine,paneId:pane});
 expect(parseNodeKey(local)).toEqual({machine:'local',paneId:pane});
 expect(sameNodeMachine(key,nodeKey(machine,other))).toBe(true);
 expect(sameNodeMachine(key,nodeKey(other,pane))).toBe(false);
 expect(GraphNodeSchema.safeParse({key,x:0,y:0}).success).toBe(true);
 expect(parseNodeKey(old)).toBeNull();
 expect(sameNodeMachine(key,old)).toBe(false);
 expect(GraphNodeSchema.safeParse({key:old,x:0,y:0}).success).toBe(false);
});
