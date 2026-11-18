import {afterEach,describe,it,expect,vi} from 'vitest';
import {Client,OperationError,type Socket} from '../src/client';
import {ProtocolError} from '../src/protocol';
import {agentTargetFixture as target,agentSnapshotFixture as snapshot,OTHER} from './agent-fixtures';
import {C,domain} from './fixtures';
const tick=async()=>{for(let i=0;i<60;i++)await Promise.resolve();};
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
 let reply:()=>Promise<Response>=async()=>Response.json(snapshot());
 const client=new Client({phase:()=>{},state:()=>{},status:()=>{},notice:()=>{},render:async()=>true},{socket:()=>socket,sleep:async()=>{},fetch:(async(path,init)=>{if(String(path)==='/api/v1/session')return Response.json({authenticated:true});calls.push({path:String(path),init:init!});return reply();}) as typeof fetch});clients.push(client);
 return {client,calls,setReply:(value:typeof reply)=>{reply=value;},async ready(){await client.start();socket.frame({event:'welcome',connection_id:C});await tick();expect(client.phase).toBe('ready');}};
}
afterEach(()=>{for(const client of clients.splice(0))client.dispose();for(const release of releases)release();releases.clear();vi.restoreAllMocks();});
describe('bounded readonly agent HTTP on the current UI connection',()=>{
 it('sends only three UUIDs with current Cookie credentials/no-store, no input grant',async()=>{
  const f=fixture();await f.ready();const result=await f.client.agentObserve(target());expect(result.agent?.kind).toBe('codex');expect(f.calls).toHaveLength(1);
  const call=f.calls[0]!;expect(call.path).toBe('/api/v1/agents/observe');expect(JSON.parse(String(call.init.body))).toEqual(target());
  expect(call.init.method).toBe('POST');expect(call.init.credentials).toBe('same-origin');expect(call.init.cache).toBe('no-store');expect(call.init.headers).toEqual({'Content-Type':'application/json'});expect(call.init.signal).toBeInstanceOf(AbortSignal);
 });
 it('does not send without actual ready epoch or with invalid target',async()=>{
  const f=fixture();await expect(f.client.agentObserve(target())).rejects.toThrow(OperationError);expect(f.calls).toHaveLength(0);await f.ready();
  await expect(f.client.agentObserve({...target(),run_id:target().pane_id})).rejects.toThrow(ProtocolError);await expect(f.client.agentObserve({...target(),pane_id:'old-1'})).rejects.toThrow(ProtocolError);expect(f.calls).toHaveLength(0);
 });
 it.each(['workspace_id','pane_id','run_id'] as const)('rejects another %s in the actual response',async(field)=>{
  const f=fixture();await f.ready();f.setReply(async()=>Response.json({...snapshot(),[field]:OTHER}));await expect(f.client.agentObserve(target())).rejects.toThrow(ProtocolError);
 });
 it('preserves only fixed matched errors and classifies network failure as unavailable',async()=>{
  const f=fixture();await f.ready();
  for(const [status,code,out] of [[401,'authentication_required','unauthorized'],[409,'agent_changed','agent_changed'],[429,'agent_busy','agent_busy'],[503,'agent_cancelled','agent_cancelled']] as const){f.setReply(async()=>Response.json({error:{code}},{status}));await expect(f.client.agentObserve(target())).rejects.toThrow(new OperationError(out));}
  for(const [status,code] of [[409,'work_changed'],[400,'agent_changed'],[503,'private exception']] as const){f.setReply(async()=>Response.json({error:{code}},{status}));await expect(f.client.agentObserve(target())).rejects.toThrow(ProtocolError);}
  f.setReply(async()=>{throw new Error('private HTTP detail');});await expect(f.client.agentObserve(target())).rejects.toThrow(new OperationError('unavailable'));
 });
 it.each(['status','type','error-type','declared-length','duplicate','utf8'] as const)('rejects invalid actual framing: %s',async(kind)=>{
  const f=fixture();await f.ready();f.setReply(async()=>kind==='status'?Response.json(snapshot(),{status:201}):kind==='type'?new Response(JSON.stringify(snapshot()),{headers:{'content-type':'text/plain'}}):kind==='error-type'?new Response('{"error":{"code":"agent_internal"}}',{status:503}):kind==='declared-length'?Response.json(snapshot(),{headers:{'content-length':'4097'}}):kind==='duplicate'?new Response('{"version":1,"\\u0076ersion":1}',{headers:{'content-type':'application/json'}}):new Response(new Uint8Array([0xff]),{headers:{'content-type':'application/json'}}));
  await expect(f.client.agentObserve(target())).rejects.toThrow(kind==='utf8'?OperationError:ProtocolError);
 });
 it.each([200,503])('bounds actual %i body bytes and waits for reader cancellation',async(status)=>{
  const f=fixture();await f.ready();let cancelling=false;const released=held<void>();
  const body=new ReadableStream<Uint8Array>({start(controller){controller.enqueue(new Uint8Array(status===200?4097:513));},cancel(){cancelling=true;return released.promise;}});
  f.setReply(async()=>new Response(body,{status,headers:{'content-type':'application/json'}}));
  let done=false;const pending=f.client.agentObserve(target()).catch(error=>error).finally(()=>{done=true;});await tick();expect(cancelling).toBe(true);expect(done).toBe(false);
  released.resolve();expect(await pending).toBeInstanceOf(ProtocolError);expect(done).toBe(true);
 });
 it('aborts but retains the real fetch promise until settlement and rejects its late result',async()=>{
  const f=fixture();await f.ready();const response=held<Response>(),cancel=held<void>();f.setReply(()=>response.promise);let done=false;
  const pending=f.client.agentObserve(target(),cancel.promise).catch(error=>error).finally(()=>{done=true;});await tick();cancel.resolve();await tick();expect(f.calls[0]!.init.signal!.aborted).toBe(true);expect(done).toBe(false);
  response.resolve(Response.json(snapshot()));expect(await pending).toEqual(new OperationError('agent_cancelled'));expect(done).toBe(true);expect(f.calls).toHaveLength(1);
 });
 it('rechecks actual epoch after a late body arrives',async()=>{
  const f=fixture();await f.ready();const response=held<Response>();f.setReply(()=>response.promise);const generation=f.client.agentGeneration;
  const pending=f.client.agentObserve(target());await tick();f.client.dispose();expect(f.client.agentGeneration).toBeGreaterThan(generation);
  response.resolve(Response.json(snapshot()));await expect(pending).rejects.toThrow(new OperationError('stale_connection'));
 });
});
