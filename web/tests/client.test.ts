import { afterEach, describe, expect, it, vi } from 'vitest';
import { Client, OperationError, type Hooks, type Socket } from '../src/client';
import { commit, domain, C, header, P, R, rows, W } from './fixtures';
import type { PaneStatus } from '../src/protocol';
interface Sent { id:number;method:string;params?:Record<string,unknown> }
class FakeSocket implements Socket {
  readyState=1;onmessage:Socket['onmessage']=null;onclose:Socket['onclose']=null;onerror:Socket['onerror']=null;
  sent:Sent[]=[];closed=false;
  handler:(value:Sent)=>void=()=>{};
  send(raw:string){const value=JSON.parse(raw) as Sent;this.sent.push(value);this.handler(value);}
  close(){this.closed=true;this.readyState=3;}
  frame(value:unknown){this.onmessage?.(new MessageEvent('message',{data:JSON.stringify(value)}));}
  reply(id:number,result:unknown){this.frame({id,result});}
  drop(){this.onclose?.(new CloseEvent('close'));}
}
const tick=async()=>{for(let i=0;i<50;i++)await Promise.resolve();};
const clients:Client[]=[];
afterEach(()=>{for(const c of clients.splice(0))c.dispose();vi.useRealTimers();});
function fixture(){
  const sockets:FakeSocket[]=[], notices:string[]=[], phases:string[]=[], rendered:unknown[]=[];
  let inputReply=true, status:PaneStatus={pane_id:P,run_id:R,status:'running',pid:123,exit:null,terminal:null,error:null};
  const fetches:{path:string;init:RequestInit|undefined}[]=[];
  let http:(path:string,init?:RequestInit)=>Response|Promise<Response>=path=>Response.json(path.endsWith('/status')?status:{authenticated:true});
  const hooks:Hooks={phase:v=>phases.push(v),state:()=>{},status:()=>{},notice:v=>notices.push(v),render:async s=>{rendered.push(s);}};
  const c=new Client(hooks,{
    fetch:(async(path,init)=>{fetches.push({path:String(path),init});return http(String(path),init);}) as typeof fetch,
    sleep:async()=>{},socket:()=>{
      const s=new FakeSocket();s.handler=value=>{
        if(value.method==='pane_ack')return;
        if(value.method==='pane_input'&&!inputReply)return;
        queueMicrotask(()=>{
          if(value.method==='state_read')s.reply(value.id,domain());
          else if(value.method==='pane_subscribe'){
            s.frame(header());s.frame(rows());s.frame(commit());s.reply(value.id,{subscribed:true});
          } else if(value.method==='pane_input') {
            const b64=String(value.params!.data_base64);s.reply(value.id,{accepted_bytes:Buffer.from(b64,'base64url').length});
          } else s.reply(value.id,value.method==='pane_unsubscribe'?{unsubscribed:true}:{pong:true});
        });
      };sockets.push(s);return s;
    },
  });clients.push(c);
  return {c,sockets,notices,phases,rendered,fetches,hooks,
    setHttp:(value:typeof http)=>{http=value;},setInputReply:(v:boolean)=>{inputReply=v;},setStatus:(v:PaneStatus)=>{status=v;},
    async ready(){await c.start();sockets.at(-1)!.frame({event:'welcome',connection_id:C});await tick();expect(c.phase).toBe('ready');},
    async selected(){await this.ready();await c.select(P);await tick();},
  };
}
describe('current browser connection and input ownership',()=>{
  it('waits for renderer completion before ACK and uses the socket grant for raw bytes',async()=>{
    const f=fixture();await f.ready();let paint!:()=>void;
    f.hooks.render=()=>new Promise<void>(resolve=>{paint=resolve;});
    const selecting=f.c.select(P);await tick();const socket=f.sockets[0]!;
    expect(socket.sent.some(v=>v.method==='pane_ack')).toBe(false);
    paint();await selecting;await tick();expect(socket.sent.filter(v=>v.method==='pane_ack')).toHaveLength(1);
    f.c.input(Uint8Array.from([0xff,0x00,0xc3]));await tick();
    const request=socket.sent.find(v=>v.method==='pane_input')!;
    expect(request.params).toEqual({pane_id:P,run_id:R,data_base64:'_wDD'});
  });
  it('does not replay accepted or queued input after disconnect and rejects old render ACK',async()=>{
    const f=fixture();await f.selected();f.setInputReply(false);
    const old=f.sockets[0]!;f.c.input(Uint8Array.from([1]));f.c.input(Uint8Array.from([2]));await tick();
    expect(old.sent.filter(v=>v.method==='pane_input')).toHaveLength(1);
    old.drop();await tick();expect(f.notices).toContain('input_discarded');
    const next=f.sockets[1]!;next.frame({event:'welcome',connection_id:R});await tick();
    expect(next.sent.filter(v=>v.method==='pane_input')).toHaveLength(0);expect(f.c.phase).toBe('ready');
    expect(old.closed).toBe(true);
  });
  it('invalidates a pending paint callback when the connection changes',async()=>{
    const f=fixture();await f.ready();let paint!:()=>void;
    f.hooks.render=()=>new Promise<void>(resolve=>{paint=resolve;});
    const selecting=f.c.select(P).catch(()=>{});await tick();const old=f.sockets[0]!;old.drop();await tick();
    paint();await selecting;await tick();expect(old.sent.some(v=>v.method==='pane_ack')).toBe(false);
  });
  it('drains already sent old-pane frames until unsubscribe completes',async()=>{
    const f=fixture();await f.selected();const s=f.sockets[0]!,original=s.handler;
    s.handler=value=>{
      if(value.method==='pane_unsubscribe') { const h=header('2','1');s.frame(h);s.frame(rows([],'2'));s.frame(commit('2')); }
      original(value);
    };
    await f.c.select(null);await tick();expect(f.c.phase).toBe('ready');expect(f.c.status).toBeNull();
    expect(s.sent.filter(v=>v.method==='pane_ack')).toHaveLength(1);
  });
  it('rejects an oversized paste atomically and preserves queued caller bytes',async()=>{
    const f=fixture();await f.selected();const s=f.sockets[0]!;f.setInputReply(false);
    expect(()=>f.c.input(new Uint8Array(65537))).toThrow(new OperationError('input_limit'));
    expect(s.sent.some(v=>v.method==='pane_input')).toBe(false);
    const bytes=new Uint8Array([1,2]);f.c.input(bytes);bytes.fill(9);await tick();
    expect(s.sent.find(v=>v.method==='pane_input')!.params!.data_base64).toBe('AQI');
    f.c.input(new Uint8Array(65534));expect(()=>f.c.input(new Uint8Array(1))).toThrow(new OperationError('input_limit'));
  });
  it('splits paste into native 8KiB chunks exactly, without converting binary to text',async()=>{
    const f=fixture();await f.selected();const bytes=new Uint8Array(16385).fill(255);f.c.input(bytes);await tick();await tick();
    const inputs=f.sockets[0]!.sent.filter(v=>v.method==='pane_input');
    expect(inputs.map(v=>Buffer.from(String(v.params!.data_base64),'base64url').length)).toEqual([8192,8192,1]);
  });
  it('shows outcome_unknown once and discards subsequent keys without replay',async()=>{
    const f=fixture();await f.selected();f.setInputReply(false);const s=f.sockets[0]!;
    f.c.input(new Uint8Array([1]));f.c.input(new Uint8Array([2]));await tick();
    s.frame({id:s.sent.find(v=>v.method==='pane_input')!.id,error:{code:'outcome_unknown'}});await tick();
    expect(f.notices).toContain('outcome_unknown');expect(s.sent.filter(v=>v.method==='pane_input')).toHaveLength(1);
  });
  it('expires a request as unknown and renews its connection rather than reusing its ticket',async()=>{
    vi.useFakeTimers();const f=fixture();await f.selected();f.setInputReply(false);
    f.c.input(new Uint8Array([1]));await tick();await vi.advanceTimersByTimeAsync(5001);await tick();
    expect(f.sockets[0]!.closed).toBe(true);expect(f.sockets).toHaveLength(2);
    expect(f.sockets[1]!.sent.filter(v=>v.method==='pane_input')).toHaveLength(0);
  });
  it('requires reauthentication after session revocation',async()=>{
    const f=fixture();await f.selected();f.setHttp(()=>new Response('',{status:401}));f.sockets[0]!.drop();await tick();
    expect(f.c.phase).toBe('auth_required');expect(f.c.state).toBeNull();expect(f.sockets).toHaveLength(1);
  });
  it('stops automatic reconnect after six unsuccessful attempts',async()=>{
    const f=fixture();f.setHttp(()=>new Response('',{status:503}));await f.c.start();await tick();await tick();
    expect(f.c.phase).toBe('offline');expect(f.fetches).toHaveLength(7);
  });
  it('fails closed for malformed native frames and duplicate welcome, with no auto retry',async()=>{
    const f=fixture();await f.selected();f.sockets[0]!.frame({...header('2','1'),cols:'2'});await tick();
    expect(f.c.phase).toBe('protocol_error');expect(f.sockets).toHaveLength(1);
    expect(()=>f.c.input(new Uint8Array([1]))).toThrow(OperationError);
  });
  it('rejects an unknown reply ticket instead of applying it to another operation',async()=>{
    const f=fixture();await f.ready();f.sockets[0]!.reply(999,{accepted_bytes:1});await tick();expect(f.c.phase).toBe('protocol_error');
  });
  it('fences resize and stop with the current connection and run, without token headers',async()=>{
    const f=fixture();await f.selected();f.setHttp(path=>Response.json(path.endsWith('/resize')?{resized:true}:{authenticated:true}));
    await f.c.resize(80,24,800,480);const request=f.fetches.at(-1)!;
    expect(request.path).toBe(`/api/v1/panes/${P}/resize`);
    expect(request.init!.headers).toEqual({'Soda-Connection-Id':C,'Soda-Run-Id':R,'Content-Type':'application/json'});
    expect(JSON.parse(request.init!.body as string)).toEqual({cols:80,rows:24,pixel_width:800,pixel_height:480});
  });
  it('distinguishes failed logout from successful server revocation',async()=>{
    const f=fixture();await f.ready();f.setHttp(()=>new Response('',{status:503}));
    await expect(f.c.logout()).rejects.toEqual(new OperationError('outcome_unknown'));expect(f.c.phase).toBe('ready');
    f.setHttp(()=>Response.json({authenticated:false}));await f.c.logout();expect(f.c.phase).toBe('auth_required');
  });
  it('creates through the current API and validates returned IDs',async()=>{
    const f=fixture();await f.ready();f.setHttp(()=>Response.json({workspace_id:W,tab_id:C,pane_id:P}));
    await expect(f.c.create('/tmp','/bin/sh')).resolves.toEqual({workspace_id:W,tab_id:C,pane_id:P});
    expect(f.fetches.at(-1)!.init!.body).toBe(JSON.stringify({cwd:'/tmp',shell:'/bin/sh'}));
    f.setHttp(()=>Response.json({workspace_id:W,tab_id:C,pane_id:'p-1'}));await expect(f.c.create('/tmp','/bin/sh')).rejects.toThrow('invalid current protocol');
  });
});

it('coalesces rapid unsent keystrokes behind a delayed reply without loss or replay',async()=>{
  const f=fixture();await f.selected();f.setInputReply(false);const socket=f.sockets[0]!;
  const first=new Uint8Array([0]);f.c.input(first);await tick();
  const text=new TextEncoder().encode('0123456789'.repeat(20));
  for(const byte of text)expect(()=>f.c.input(new Uint8Array([byte]))).not.toThrow();
  const pending=socket.sent.find(v=>v.method==='pane_input')!;f.setInputReply(true);socket.reply(pending.id,{accepted_bytes:1});await tick();await tick();
  const sent=socket.sent.filter(v=>v.method==='pane_input').map(v=>Buffer.from(String(v.params!.data_base64),'base64url'));
  expect(sent).toHaveLength(2);expect(Buffer.concat(sent)).toEqual(Buffer.concat([Buffer.from(first),Buffer.from(text)]));
});
it('rejects malformed subscription acknowledgements',async()=>{
  const f=fixture();await f.ready();const s=f.sockets[0]!, original=s.handler;
  s.handler=value=>value.method==='pane_subscribe'?queueMicrotask(()=>s.reply(value.id,{subscribed:false})):original(value);
  await expect(f.c.select(P)).rejects.toThrow('invalid current protocol');expect(f.c.phase).toBe('protocol_error');
});
it('does not report success for a malformed logout response',async()=>{
  const f=fixture();await f.ready();f.setHttp(()=>Response.json({authenticated:true}));
  await expect(f.c.logout()).rejects.toThrow('invalid current protocol');expect(f.c.phase).toBe('ready');
});

it('keeps the active input budget through a same-connection selection change',async()=>{
  const f=fixture();await f.selected();f.setInputReply(false);const s=f.sockets[0]!;
  f.c.input(new Uint8Array(8192));await tick();
  const pending=s.sent.find(v=>v.method==='pane_input')!;
  await f.c.select(null);await f.c.select(P);
  s.reply(pending.id,{accepted_bytes:8192});await tick();
  expect(()=>f.c.input(new Uint8Array(73728))).toThrow(new OperationError('input_limit'));
  expect(()=>f.c.input(new Uint8Array(65536))).not.toThrow();
});
it('bounds reconnect attempts when every selected subscription closes before its first snapshot',async()=>{
 const f=fixture();await f.selected();f.sockets[0]!.drop();let last=f.sockets[0]!;
 for(let i=0;i<7;i++){
  await tick();const socket=f.sockets.at(-1)!;if(socket===last)break;last=socket;const handler=socket.handler;
  socket.handler=value=>{if(value.method==='pane_subscribe')queueMicrotask(()=>socket.drop());else handler(value);};
  socket.frame({event:'welcome',connection_id:C});await tick();await tick();
 }
 expect(f.c.phase).toBe('offline');expect(f.sockets).toHaveLength(7);
});

it('sends one current topology intent and validates its result without changing selection',async()=>{
 const f=fixture();await f.selected();f.setHttp(()=>Response.json({tab_id:C,pane_id:R}));
 const edit={op:'add_tab' as const,workspace_id:W,cwd:'/tmp',shell:'/bin/sh'};
 await expect(f.c.edit(edit)).resolves.toEqual({tab_id:C,pane_id:R});
 const calls=f.fetches.filter(v=>v.path==='/api/v1/workspace-operations');expect(calls).toHaveLength(1);
 expect(calls[0]!.init).toMatchObject({method:'POST',credentials:'same-origin',headers:{'Content-Type':'application/json'},body:JSON.stringify(edit)});
 expect(f.c.status?.pane_id).toBe(P);
 f.setHttp(()=>Response.json({tab_id:C,pane_id:'p-1'}));await expect(f.c.edit(edit)).rejects.toThrow('invalid current protocol');
});
it('does not apply a delayed topology reply to a renewed connection or replay it',async()=>{
 const f=fixture();await f.ready();let release!:(response:Response)=>void;
 f.setHttp(()=>new Promise<Response>(resolve=>{release=resolve;}));
 const operation=f.c.edit({op:'close_pane',pane_id:P});f.c.dispose();
 release(Response.json({closed:true}));await expect(operation).rejects.toEqual(new OperationError('outcome_unknown'));
 expect(f.fetches.filter(v=>v.path==='/api/v1/workspace-operations')).toHaveLength(1);expect(f.c.phase).toBe('offline');
});
it('rejects oversized topology input before HTTP and reports explicit validation errors',async()=>{
 const f=fixture();await f.ready();const before=f.fetches.length;
 await expect(f.c.edit({op:'rename_pane',pane_id:P,label:'あ'.repeat(8192)})).rejects.toEqual(new OperationError('invalid_input'));
 expect(f.fetches).toHaveLength(before);
 f.setHttp(()=>new Response('',{status:400}));await expect(f.c.edit({op:'close_pane',pane_id:P})).rejects.toEqual(new OperationError('invalid_input'));
 expect(f.fetches.filter(v=>v.path==='/api/v1/workspace-operations')).toHaveLength(1);
});

it('sends the confirmed close set once and refreshes state after a conflict without replaying deletion',async()=>{
 const f=fixture();await f.selected();f.setHttp(()=>new Response('',{status:409}));
 await expect(f.c.edit({op:'close_tab',tab_id:domain().snapshot.workspaces[0]!.tabs[0]!.id,expected_pane_ids:[P]})).rejects.toEqual(new OperationError('conflict'));
 const operation=f.fetches.filter(v=>v.path==='/api/v1/workspace-operations');expect(operation).toHaveLength(1);expect(JSON.parse(operation[0]!.init!.body as string).expected_pane_ids).toEqual([P]);
 const socket=f.sockets[0]!,handler=socket.handler,fresh=domain();fresh.snapshot.workspaces[0]!.label='refreshed';
 socket.handler=value=>{if(value.method==='state_read')queueMicrotask(()=>socket.reply(value.id,fresh));else handler(value);};
 await f.c.refreshState();expect(f.c.state?.snapshot.workspaces[0]!.label).toBe('refreshed');expect(f.c.status?.pane_id).toBe(P);expect(f.fetches.filter(v=>v.path==='/api/v1/workspace-operations')).toHaveLength(1);
});
it('does not roll back a newer notification when a state-read continuation runs later',async()=>{
 const f=fixture();await f.ready();const socket=f.sockets[0]!,handler=socket.handler,read=domain(),later=domain();
 read.snapshot.workspaces[0]!.label='read';later.snapshot.workspaces[0]!.label='later';
 socket.handler=value=>{if(value.method==='state_read')queueMicrotask(()=>{socket.reply(value.id,read);socket.frame({event:'state_changed',state:later});});else handler(value);};
 await f.c.refreshState();await tick();expect(f.c.state?.snapshot.workspaces[0]!.label).toBe('later');
});
