import { createPinia, setActivePinia } from 'pinia';
import { expect, it, vi } from 'vitest';
import { useGraphStore } from '../adopted/packages/web/src/store/graph';
import { useViewStore } from '../adopted/packages/web/src/store/view';
import type { Graph } from '@sodashitsu/protocol';
import { C, P, R } from '../tests/fixtures';
import { deliverGraphLimit } from './native-graph-limit';
import type { Client } from '../src/client';

it('uses the native limit event once whether the graph is visible or retired',()=>{
  setActivePinia(createPinia());
  const graph=useGraphStore(),view=useViewStore(),toast=vi.spyOn(view,'toast');
  graph.useNativeLimitAuthority();
  const before:Graph={rev:1,paused:false,nodes:[],links:[{id:C,kind:'supervise',from:`local:${P}`,to:`local:${R}`,limit:2,count:1,paused:null}]};
  graph.applyGraph(before,'fresh');
  graph.applyGraph({...before,links:[{...before.links[0]!,count:2,paused:'limit'}]},'event');
  expect(toast).not.toHaveBeenCalled();
  graph.notifyNativeLimit(C,2);
  expect(toast).toHaveBeenCalledOnce();
  graph.retire();graph.notifyNativeLimit(C,2,{from:`local:${P}`,to:`local:${R}`});
  expect(toast).toHaveBeenCalledTimes(2);
});

it('does not publish a late hidden graph lookup from a retired connection',async()=>{
  let connection='old', resolve!:(value:unknown)=>void;
  const client={get connectionId(){return connection;},graphLinkSettings:()=>new Promise(yes=>{resolve=yes;})} as unknown as Client;
  const notify=vi.fn();
  const pending=deliverGraphLimit(client,'old',{link:C,limit:3},()=>true,()=>undefined,notify);
  connection='new';resolve({revision:1,paused:false,links:[]});await pending;
  expect(notify).not.toHaveBeenCalled();
});

it('clears active fired timers when the screen is retired',()=>{
  vi.useFakeTimers();
  try {
    setActivePinia(createPinia());const graph=useGraphStore();
    graph.applyFired({linkId:C,at:1,result:'waiting'});expect(graph.firing.size).toBe(1);
    graph.retire();expect(graph.firing.size).toBe(0);
    vi.advanceTimersByTime(2000);expect(graph.firing.size).toBe(0);
  } finally {vi.useRealTimers();}
});
