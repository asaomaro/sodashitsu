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

it('retires old socket events and held reads while accepting a lower revision on reconnect', async () => {
  const oldSocket = new FakeSocket(), newSocket = new FakeSocket();
  let connections = 0, reads = 0, releaseOld!: (value: Response) => void;
  const oldRead = new Promise<Response>(resolve => { releaseOld = resolve; });
  client = new Client({ phase: () => {}, state: () => {}, status: () => {}, render: async () => true, notice: () => {} }, {
    socket: () => connections++ === 0 ? oldSocket : newSocket,
    sleep: ms => ms <= 80 ? Promise.resolve() : new Promise(() => {}),
    fetch: (async path => {
      if (String(path) === '/api/v1/session') return Response.json({ authenticated: true });
      reads++;
      if (reads === 1) return Response.json(empty(9));
      if (reads === 2) return oldRead;
      return Response.json(empty(2));
    }) as typeof fetch,
  });
  await client.start();
  oldSocket.frame({ event: 'welcome', connection_id: C });
  await tick();
  const oldController = new ScheduleController(client, () => {});
  await oldController.start();
  expect(oldController.document?.revision).toBe(9);
  const oldMessage = oldSocket.onmessage!;
  oldSocket.frame({ event: 'schedules_changed', revision: 10 });
  await vi.waitFor(() => expect(reads).toBe(2));
  oldSocket.drop();
  oldController.dispose();

  await client.start();
  newSocket.frame({ event: 'welcome', connection_id: C });
  await tick();
  const current = new ScheduleController(client, () => {});
  await current.start();
  expect(current.document?.revision).toBe(2);
  expect(reads).toBe(3);

  oldMessage(new MessageEvent('message', { data: JSON.stringify({ event: 'schedules_changed', revision: 999 }) }));
  releaseOld(Response.json(empty(10)));
  await tick();
  expect(current.document?.revision).toBe(2);
  expect(reads).toBe(3);
  current.dispose();
});

it('does not replay an uncertain run on the new connection', async () => {
  const oldSocket = new FakeSocket(), newSocket = new FakeSocket();
  let connections = 0, sends = 0, release!: (value: Response) => void;
  const held = new Promise<Response>(resolve => { release = resolve; });
  client = new Client({ phase: () => {}, state: () => {}, status: () => {}, render: async () => true, notice: () => {} }, {
    socket: () => connections++ === 0 ? oldSocket : newSocket,
    sleep: ms => ms <= 80 ? Promise.resolve() : new Promise(() => {}),
    fetch: (async (path, init) => {
      if (String(path) === '/api/v1/session') return Response.json({ authenticated: true });
      if (String(path).endsWith('/run') && init?.method === 'POST') {
        sends++;
        return sends === 1 ? held : Response.json({ id: C, revision: 2 }, { status: 202 });
      }
      return Response.json(empty(0));
    }) as typeof fetch,
  });
  await client.start(); oldSocket.frame({ event: 'welcome', connection_id: C }); await tick();
  const oldController = new ScheduleController(client, () => {}); await oldController.start();
  const pending = oldController.run(W);
  expect(sends).toBe(1);
  vi.useFakeTimers();
  let current: ScheduleController | undefined;
  try {
    oldSocket.drop();
    await expect(pending).rejects.toMatchObject({ code: 'outcome_unknown' });
    oldController.dispose();
    await client.start(); newSocket.frame({ event: 'welcome', connection_id: C }); await tick();
    current = new ScheduleController(client, () => {}); await current.start();
    release(Response.json({ id: C, revision: 1 }, { status: 202 }));
    await vi.advanceTimersByTimeAsync(100);
    expect(sends).toBe(1);
  } finally {
    current?.dispose();
    vi.useRealTimers();
  }
});
