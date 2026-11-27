import { afterEach, expect, it, vi } from 'vitest';
import { Client, type Socket } from '../src/client';
import { ProtocolError } from '../src/protocol';
import { ScheduleController, formatScheduleTime, parseScheduleTime, scheduleDocument, type ScheduleDraft } from '../src/schedules';
import { C, W, domain } from './fixtures';

const empty = (revision:number) => ({schema_version:1,revision,jobs:[],runs:[]});
const draft:ScheduleDraft = {label:'job',enabled:true,trigger:{kind:'once',at_ms:1800000000000},action:{kind:'command',workspace_id:W,command:'printf hi'},timeout_seconds:30};
const tick = async () => { for(let i=0;i<80;i++) await Promise.resolve(); };
class FakeSocket implements Socket {
  readyState=1; onmessage:Socket['onmessage']=null; onclose:Socket['onclose']=null; onerror:Socket['onerror']=null;
  sent:{id:number;method:string}[]=[];
  send(raw:string){const packet=JSON.parse(raw);this.sent.push(packet);queueMicrotask(()=>{
    const result=packet.method==='state_read'?domain():packet.method==='schedules_subscribe'?{revision:0}:packet.method==='schedules_unsubscribe'?{unsubscribed:true}:{pong:true};
    this.frame({id:packet.id,result});
  });}
  frame(value:unknown){this.onmessage?.(new MessageEvent('message',{data:JSON.stringify(value)}));}
  close(){this.readyState=3;}
  drop(){this.onclose?.(new CloseEvent('close'));}
}
let client:Client|undefined;
afterEach(()=>{client?.dispose();client=undefined;});

it('validates documents, local DST times and preserves unedited milliseconds',()=>{
  expect(scheduleDocument(empty(0)).revision).toBe(0);
  expect(()=>scheduleDocument(empty(Number.MAX_SAFE_INTEGER+1))).toThrow(ProtocolError);
  expect(()=>scheduleDocument({...empty(1),jobs:[{id:C,draft,next_ms:null,updated_ms:0}]})).toThrow(ProtocolError);
  const old=process.env.TZ;try{
    process.env.TZ='Asia/Tokyo';const saved=Date.parse('2026-11-28T05:15:27.123Z');
    expect(formatScheduleTime(saved)).toBe('2026-11-28T14:15');
    expect(parseScheduleTime('2026-11-28T14:15',saved)).toBe(saved);
    expect(parseScheduleTime('2026-11-28T14:15')).toBe(Date.parse('2026-11-28T05:15:00Z'));
    expect(()=>parseScheduleTime('2026-02-30T12:00')).toThrow(ProtocolError);
    process.env.TZ='America/New_York';
    expect(parseScheduleTime('2026-11-01T01:30')).toBe(Date.parse('2026-11-01T05:30:00Z'));
    expect(parseScheduleTime('2026-03-08T02:30')).toBe(Date.parse('2026-03-08T07:30:00Z'));
  }finally{process.env.TZ=old;}
});

it('coalesces revisions, blocks duplicates and retires an uncertain write on socket loss',async()=>{
  const socket=new FakeSocket();let list=0, sends=0, resolveWrite!:(value:Response)=>void;
  const delayed=new Promise<Response>(resolve=>{resolveWrite=resolve;});
  client=new Client({phase:()=>{},state:()=>{},status:()=>{},render:async()=>true,notice:()=>{}},{
    socket:()=>socket,sleep:ms=>ms<=80?Promise.resolve():new Promise(()=>{}),fetch:(async(path,init)=>{
      if(String(path)==='/api/v1/session')return Response.json({authenticated:true});
      if(init?.method==='POST'){sends++;return delayed;}
      list++;return Response.json(empty(list===1?0:list===2?1:2));
    }) as typeof fetch,
  });
  await client.start();socket.frame({event:'welcome',connection_id:C});await tick();
  const controller=new ScheduleController(client,()=>{});await controller.start();expect(controller.document?.revision).toBe(0);
  socket.frame({event:'schedules_changed',revision:2});await vi.waitFor(()=>expect(controller.document?.revision).toBe(2));expect(list).toBe(3);
  const pending=controller.create(draft);const duplicate=controller.create(draft);
  await expect(duplicate).rejects.toMatchObject({code:'busy'});expect(sends).toBe(1);
  socket.drop();await expect(pending).rejects.toMatchObject({code:'outcome_unknown'});
  resolveWrite(Response.json({id:C,revision:3},{status:201}));await tick();expect(sends).toBe(1);
  expect(controller.document?.revision).toBe(2);controller.dispose();
});

it('distinguishes a confirmed rejection from a malformed error response',async()=>{
  const socket=new FakeSocket();let writes=0;
  client=new Client({phase:()=>{},state:()=>{},status:()=>{},render:async()=>true,notice:()=>{}},{
    socket:()=>socket,sleep:ms=>ms<=80?Promise.resolve():new Promise(()=>{}),fetch:(async(path,init)=>{
      if(String(path)==='/api/v1/session')return Response.json({authenticated:true});
      if(init?.method==='POST'){
        writes++;
        return Response.json(writes===1?{error:{code:'invalid_request'}}:{error:{code:'untrusted'}},{status:409});
      }
      return Response.json(empty(0));
    }) as typeof fetch,
  });
  await client.start();socket.frame({event:'welcome',connection_id:C});await tick();
  const controller=new ScheduleController(client,()=>{});await controller.start();
  await expect(controller.create(draft)).rejects.toMatchObject({code:'conflict'});
  await expect(controller.create(draft)).rejects.toMatchObject({code:'outcome_unknown'});
  expect(writes).toBe(2);controller.dispose();
});
