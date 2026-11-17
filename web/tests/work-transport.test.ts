import {afterEach,describe,it,expect,vi} from 'vitest';
import {Client,OperationError,type Socket} from '../src/client';
import {ProtocolError} from '../src/protocol';
import {WORK_SMALL_BYTES,WORK_LARGE_BYTES} from '../src/work-inspection';
import {workCatalogueFixture,workReadFixture,WC,WI,WR,OTHER} from './work-fixtures';
import {C,W,domain} from './fixtures';
const tick=async()=>{for(let i=0;i<80;i++)await Promise.resolve();};
const releases=new Set<()=>void>();
function held<T>(){let resolve!:(value:T)=>void;const promise=new Promise<T>(r=>{resolve=r;});const release=()=>resolve(undefined as T);releases.add(release);return {promise,resolve(value:T){releases.delete(release);resolve(value);}};}
class UnitSocket implements Socket {
 readyState=1;onmessage:Socket['onmessage']=null;onclose:Socket['onclose']=null;onerror:Socket['onerror']=null;
 send(raw:string){const request=JSON.parse(raw);queueMicrotask(()=>this.frame({id:request.id,result:request.method==='state_read'?domain():{pong:true}}));}
 close(){this.readyState=3;}
 frame(value:unknown){this.onmessage?.(new MessageEvent('message',{data:JSON.stringify(value)}));}
}
const clients:Client[]=[];
function fixture(){
 const socket=new UnitSocket(),calls:{path:string;init:RequestInit}[]=[];
 let reply:(path:string,init:RequestInit)=>Promise<Response>=async(path,init)=>Response.json(path.endsWith('/inspect')?workCatalogueFixture():workReadFixture('body',JSON.parse(String(init.body)).path));
 const client=new Client({phase:()=>{},state:()=>{},status:()=>{},notice:()=>{},render:async()=>true},{socket:()=>socket,sleep:async()=>{},fetch:(async(path,init)=>{if(String(path)==='/api/v1/session')return Response.json({authenticated:true});calls.push({path:String(path),init:init!});return reply(String(path),init!);}) as typeof fetch});clients.push(client);
 return {client,calls,setReply:(value:typeof reply)=>{reply=value;},async ready(){await client.start();socket.frame({event:'welcome',connection_id:C});await tick();expect(client.phase).toBe('ready');}};
}
afterEach(()=>{for(const client of clients.splice(0))client.dispose();for(const release of releases)release();releases.clear();vi.restoreAllMocks();});
describe('bounded current work HTTP through the native connection',()=>{
 it('sends only current POST JSON with same-origin session/no-store and verifies body bytes',async()=>{
  const f=fixture();await f.ready();expect((await f.client.workInspect(W,'codex')).workspace_id).toBe(W);
  expect((await f.client.workRead(WC,WI,null)).text).toBe('body');expect((await f.client.workRead(WC,WI,'resource.txt')).path).toBe('resource.txt');
  expect(f.calls.map(c=>c.path)).toEqual(['/api/v1/work/inspect','/api/v1/work/read','/api/v1/work/read']);
  expect(JSON.parse(String(f.calls[0]!.init.body))).toEqual({workspace_id:W,kind:'codex'});expect(JSON.parse(String(f.calls[1]!.init.body))).toEqual({catalogue_id:WC,item_id:WI,path:null});
  for(const c of f.calls){expect(c.init.method).toBe('POST');expect(c.init.credentials).toBe('same-origin');expect(c.init.cache).toBe('no-store');expect(c.init.headers).toEqual({'Content-Type':'application/json'});expect(c.init.signal).toBeInstanceOf(AbortSignal);}
 });
 it('requires a ready actual connection before sending and rejects invalid requests locally',async()=>{
  const f=fixture();await expect(f.client.workInspect(W,'codex')).rejects.toThrow(OperationError);expect(f.calls).toHaveLength(0);await f.ready();
  await expect(f.client.workInspect('old-1','codex')).rejects.toThrow(ProtocolError);await expect(f.client.workRead(WC,WI,'../escape')).rejects.toThrow(ProtocolError);expect(f.calls).toHaveLength(0);
 });
 it.each(['workspace','kind'] as const)('rejects inspect result correlated to another %s',async(field)=>{
  const f=fixture();await f.ready();f.setReply(async()=>Response.json({...workCatalogueFixture(),...(field==='workspace'?{workspace_id:OTHER}:{kind:'claude'})}));await expect(f.client.workInspect(W,'codex')).rejects.toThrow(ProtocolError);
 });
 it.each(['catalogue','item','path','hash'] as const)('rejects selected result with another %s',async(field)=>{
  const f=fixture();await f.ready();f.setReply(async()=>Response.json({...workReadFixture(),...(field==='catalogue'?{catalogue_id:OTHER}:field==='item'?{item_id:WR}:field==='path'?{path:'other.txt'}:{text:'different'})}));await expect(f.client.workRead(WC,WI,null)).rejects.toThrow(ProtocolError);
 });
 it('keeps readonly IO failures definite and accepts only fixed matched error envelopes',async()=>{
  const f=fixture();await f.ready();f.setReply(async()=>Response.json({error:{code:'work_io'}},{status:503}));await expect(f.client.workInspect(W,'codex')).rejects.toThrow(new OperationError('work_io'));
  f.setReply(async()=>Response.json({error:{code:'authentication_required'}},{status:401}));await expect(f.client.workInspect(W,'codex')).rejects.toThrow(new OperationError('unauthorized'));
  for(const [status,code] of [[409,'file_changed'],[400,'work_changed'],[503,'private exception']] as const){f.setReply(async()=>Response.json({error:{code}},{status}));await expect(f.client.workInspect(W,'codex')).rejects.toThrow(ProtocolError);}
  f.setReply(async()=>{throw new Error('private transport failure');});await expect(f.client.workInspect(W,'codex')).rejects.toThrow(new OperationError('unavailable'));
 });
 it.each(['success-status','success-type','error-type','declared-length','duplicate'] as const)('rejects invalid response framing: %s',async(kind)=>{
  const f=fixture();await f.ready();f.setReply(async()=>kind==='success-status'?Response.json(workCatalogueFixture(),{status:201}):kind==='success-type'?new Response(JSON.stringify(workCatalogueFixture()),{headers:{'content-type':'text/plain'}}):kind==='error-type'?new Response('{"error":{"code":"work_io"}}',{status:503}):kind==='declared-length'?Response.json(workCatalogueFixture(),{headers:{'content-length':String(WORK_LARGE_BYTES+1)}}):new Response('{"kind":"codex","\\u006bind":"claude"}',{headers:{'content-type':'application/json'}}));
  await expect(f.client.workInspect(W,'codex')).rejects.toThrow(ProtocolError);
 });
 it.each([200,503])('bounds actual streamed %i bytes and cancels the reader on overflow',async(status)=>{
  const f=fixture();await f.ready();let cancelled=false;const maximum=status===200?WORK_LARGE_BYTES:WORK_SMALL_BYTES;
  const body=new ReadableStream<Uint8Array>({start(controller){controller.enqueue(new Uint8Array(maximum+1));},cancel(){cancelled=true;}});
  f.setReply(async()=>new Response(body,{status,headers:{'content-type':'application/json'}}));await expect(f.client.workInspect(W,'codex')).rejects.toThrow(ProtocolError);expect(cancelled).toBe(true);
 });
 it('does not adopt invalid UTF8 as decoded or repaired JSON',async()=>{
  const f=fixture();await f.ready();f.setReply(async()=>new Response(new Uint8Array([0xff]),{headers:{'content-type':'application/json'}}));await expect(f.client.workInspect(W,'codex')).rejects.toThrow(OperationError);
 });
 it('signals cancellation but keeps the actual fetch promise pending until it settles',async()=>{
  const f=fixture();await f.ready();const response=held<Response>(),cancel=held<void>();f.setReply(()=>response.promise);let finished=false;
  const pending=f.client.workInspect(W,'codex',cancel.promise).finally(()=>{finished=true;});await tick();cancel.resolve();await tick();expect(f.calls[0]!.init.signal!.aborted).toBe(true);expect(finished).toBe(false);
  response.resolve(Response.json(workCatalogueFixture()));await pending;expect(finished).toBe(true);expect(f.calls).toHaveLength(1);
 });
 it('checks connection epoch again after delayed HTTP completion',async()=>{
  const f=fixture();await f.ready();const response=held<Response>();f.setReply(()=>response.promise);const pending=f.client.workInspect(W,'codex');await tick();f.client.dispose();response.resolve(Response.json(workCatalogueFixture()));await expect(pending).rejects.toThrow(new OperationError('stale_connection'));
 });
 it('checks connection epoch again after asynchronous actual SHA256 verification',async()=>{
  const f=fixture();await f.ready();const entered=held<void>(),release=held<void>(),digest=crypto.subtle.digest.bind(crypto.subtle);
  vi.spyOn(crypto.subtle,'digest').mockImplementation(async(...args)=>{const result=await digest(...args);entered.resolve();await release.promise;return result;});
  const pending=f.client.workRead(WC,WI,null);await entered.promise;f.client.dispose();release.resolve();await expect(pending).rejects.toThrow(new OperationError('stale_connection'));
 });
});
