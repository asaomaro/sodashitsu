import { describe, expect, it, vi } from 'vitest';
import { accountCost } from '../src/agent-usage-accounts';
import { AccountCostLoader } from '../adopted/packages/web/src/dashboard/accountCostLoader';
const key='0123456789abcdef';
const scan={version:1,account_key:key,total_usd:null,sessions:0,unpriced_sessions:0,by_model:[],by_effort:[],partial:true,scanning:true,as_of_ms:12};
const done={...scan,total_usd:0,sessions:1,unpriced_sessions:0,partial:false,scanning:false};
describe('account cost',()=>{
  it('distinguishes scanning, missing price, and a real zero and correlates the key',()=>{
    expect(accountCost(scan,key).totalUsd).toBeUndefined();
    expect(accountCost(done,key).totalUsd).toBe(0);
    expect(()=>accountCost({...scan,total_usd:0},key)).toThrow();
    expect(()=>accountCost({...done,account_key:'ffffffffffffffff'},key)).toThrow();
    expect(()=>accountCost({...done,by_model:[{label:'a\n',usd:0,sessions:1}]},key)).toThrow();
    expect(()=>accountCost({...done,by_model:Array(66).fill({label:'a',usd:0,sessions:1})},key)).toThrow();
  });
  it('retries the actual capacity response before publishing a terminal result',async()=>{
    vi.useFakeTimers();
    try {
      const loader=new AccountCostLoader(), published:unknown[]=[];
      const read=vi.fn().mockRejectedValueOnce({code:'capacity'}).mockResolvedValueOnce(accountCost(done,key));
      const task=loader.load(read,()=>true,value=>published.push(value),()=>{},()=>{});
      await vi.advanceTimersByTimeAsync(250);await task;
      expect(read).toHaveBeenCalledTimes(2);expect(published).toHaveLength(1);
    } finally {vi.useRealTimers();}
  });
  it('discards a late reply after the selected account leaves the current list',async()=>{
    const loader=new AccountCostLoader(), published:unknown[]=[];let listed=true;
    let release!:(value:ReturnType<typeof accountCost>)=>void;
    const task=loader.load(()=>new Promise(resolve=>{release=resolve;}),()=>listed,value=>published.push(value),()=>{},()=>{});
    listed=false;loader.invalidate();release(accountCost(done,key));await task;
    expect(published).toEqual([]);
  });
  it('continues a scanning response and invalidation fences a late reply',async()=>{
    vi.useFakeTimers();
    try {
      const loader=new AccountCostLoader(), published:unknown[]=[];let release!:(value:ReturnType<typeof accountCost>)=>void;
      const read=vi.fn().mockResolvedValueOnce(accountCost(scan,key)).mockImplementationOnce(()=>new Promise(resolve=>{release=resolve;}));
      const task=loader.load(read,()=>true,value=>published.push(value),()=>{},()=>{});
      await vi.advanceTimersByTimeAsync(250);expect(read).toHaveBeenCalledTimes(2);
      loader.invalidate();release(accountCost(done,key));await task;
      expect(published).toHaveLength(1);expect((published[0] as {scanning:boolean}).scanning).toBe(true);
    } finally {vi.useRealTimers();}
  });
});
