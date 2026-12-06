import {afterEach,expect,it,vi} from 'vitest';
import {EmbeddedGridLease} from '../candidate/native-terminal-components';
import type {Client} from '../src/client';
afterEach(()=>vi.useRealTimers());
it('releases the same token when a pending acquire completes after close',async()=>{
 let reply!: (value:{status:'acquired';generation:bigint})=>void;
 const calls:unknown[][]=[];
 const client={onPaneGridChanged:()=>()=>{},paneGrid:(...args:unknown[])=>{calls.push(args);return calls.length===1?new Promise<{status:'acquired';generation:bigint}>(resolve=>reply=resolve):Promise.resolve({status:'released',generation:2n});}} as unknown as Client;
 const lease=new EmbeddedGridLease(client,'pane','run',()=>true,()=>{});
 lease.resize({cols:80,rows:24,pixel_width:800,pixel_height:480});lease.close();reply({status:'acquired',generation:1n});
 for(let i=0;i<10;i++)await Promise.resolve();
 expect(calls.map(c=>c[3])).toEqual(['acquire','release']);expect(calls[1]![2]).toBe(calls[0]![2]);
});
it('retries busy after a newer generation arrives before its reply',async()=>{
 let event!:(p:string,r:string,g:bigint)=>void, reply!:(value:{status:'busy';generation:bigint})=>void;
 const calls:unknown[][]=[];
 const client={onPaneGridChanged:(cb:typeof event)=>{event=cb;return ()=>{};},paneGrid:(...args:unknown[])=>{calls.push(args);return calls.length===1?new Promise<{status:'busy';generation:bigint}>(resolve=>reply=resolve):Promise.resolve({status:'acquired',generation:2n});}} as unknown as Client;
 const lease=new EmbeddedGridLease(client,'pane','run',()=>true,()=>{});
 lease.resize({cols:80,rows:24,pixel_width:800,pixel_height:480});event('pane','run',2n);reply({status:'busy',generation:1n});
 for(let i=0;i<10;i++)await Promise.resolve();expect(calls.map(c=>c[3])).toEqual(['acquire','acquire']);lease.close();
});

it('releases the same capture token after an acquire response is unknown',async()=>{
 const calls:unknown[][]=[];
 const client={onPaneGridChanged:()=>()=>{},paneGrid:(...args:unknown[])=>{calls.push(args);return calls.length===1?Promise.reject(new Error('unknown')):Promise.resolve({status:'released',generation:2n});}} as unknown as Client;
 const lease=new EmbeddedGridLease(client,'pane','run',()=>true,()=>{});
 lease.resize({cols:80,rows:24,pixel_width:800,pixel_height:480});
 for(let i=0;i<10;i++)await Promise.resolve();
 expect(calls.map(c=>c[3])).toEqual(['acquire','release']);expect(calls[1]![2]).toBe(calls[0]![2]);
});
