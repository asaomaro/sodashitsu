import { expect, it, vi } from 'vitest';
import { SubagentHistoryReader } from '../adopted/packages/client-core/src/agent/SubagentHistoryReader';
const revision='11111111-1111-4111-8111-111111111111';
it('uses the typed port for bounded pages and rejects a stale scope',async()=>{
  let scope:string|null='parent';let resolve!:(value:any)=>void;
  const read=vi.fn(()=>new Promise<any>(r=>{resolve=r;})), changed=vi.fn();
  const reader=new SubagentHistoryReader({read},()=>scope,changed,()=>true);
  const pending=reader.refresh();expect(read).toHaveBeenCalledWith(0,64,undefined);
  scope='other';resolve({status:'ok',items:[],offset:0,revision,reset:false,more:false,omittedBefore:false,incomplete:true});await pending;
  expect(reader.state.items).toEqual([]);expect(reader.state.status).toBe('unavailable');
});
it('passes the server next offset and restarts on a reset page',async()=>{
  const second='22222222-2222-4222-8222-222222222222';
  const page=(offset:number,rev:string,reset:boolean,more:boolean)=>({status:'ok' as const,items:[],offset,revision:rev,reset,more,omittedBefore:false,incomplete:true});
  const read=vi.fn().mockResolvedValueOnce(page(64,revision,false,true)).mockResolvedValueOnce(page(2,second,true,false));
  const reader=new SubagentHistoryReader({read},()=> 'parent',()=>{},()=>true);
  await reader.refresh();await reader.more();
  expect(read).toHaveBeenNthCalledWith(2,64,64,revision);
  expect(reader.state).toMatchObject({offset:2,revision:second,more:false,incomplete:true});reader.dispose();
});
