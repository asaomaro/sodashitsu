import { expect, it, vi } from 'vitest';
import type { Client } from '../src/client';
import { NativeSchedules, fromView, scheduleView } from './native-schedules';
import { C, W } from '../tests/fixtures';

const draft = {label:'job',enabled:true,trigger:{type:'once' as const,at:'2027-01-01T00:00:00.123Z'},
  action:{type:'command' as const,workspaceId:W,command:'printf hello'},timeoutSeconds:20};
it('round trips current schedule values and retains unknown run outcomes', () => {
  const native=fromView(draft);
  const document={schema_version:1 as const,revision:2,jobs:[{id:C,draft:native,next_ms:native.trigger.kind==='once'?native.trigger.at_ms:null,updated_ms:1800000000000}],
    runs:[{id:'2b26770e-d8bc-4ae4-a8ee-7a6ce13b314a',job_id:C,draft:{...native,action:{kind:'agent' as const,pane_id:W,text:'hello'}},started_ms:1800000000000,
      state:{phase:'finished' as const,kind:'unknown' as const,at_ms:1800000000001,exit_code:null,output:''}}]};
  const view=scheduleView(document);
  expect(view.jobs[0]?.trigger).toEqual(draft.trigger);
  expect(view.runs[0]?.status).toBe('unknown');
  expect(()=>fromView({...draft,trigger:{type:'once',at:'2027-02-30T00:00:00Z'}})).toThrow();
});

it('requires a readback at the receipt revision and retires the screen subscription', async () => {
  const native=fromView(draft); let document:unknown={schema_version:1,revision:0,jobs:[],runs:[]};
  const unwatch=vi.fn(async()=>{});
  const client={scheduleConnection:()=>()=>true,watchSchedules:async()=>0,unwatchSchedules:unwatch,
    scheduleHttp:async (_path:string,init:RequestInit)=>{
      if(init.method==='POST') {document={schema_version:1,revision:1,jobs:[{id:C,draft:native,next_ms:native.trigger.kind==='once'?native.trigger.at_ms:null,updated_ms:1800000000000}],runs:[]};return {id:C,revision:1};}
      return document;
    }} as unknown as Client;
  const schedules=new NativeSchedules(client);await schedules.open(()=>{});
  expect((await schedules.save(undefined,draft)).id).toBe(C);
  expect((await schedules.list()).jobs).toHaveLength(1);
  schedules.close();expect(unwatch).toHaveBeenCalledOnce();
  await expect(schedules.list()).rejects.toMatchObject({code:'stale_connection'});
});

it('does not retry a successful write whose receipt cannot be confirmed in readback', async () => {
  let writes=0;
  const client={scheduleConnection:()=>()=>true,watchSchedules:async()=>0,unwatchSchedules:async()=>{},
    scheduleHttp:async (_path:string,init:RequestInit)=>{
      if(init.method==='POST'){writes++;return {id:C,revision:1};}
      return {schema_version:1,revision:writes?1:0,jobs:[],runs:[]};
    }} as unknown as Client;
  const schedules=new NativeSchedules(client);await schedules.open(()=>{});
  await expect(schedules.save(undefined,draft)).rejects.toMatchObject({code:'outcome_unknown'});
  expect(writes).toBe(1);schedules.close();
});
