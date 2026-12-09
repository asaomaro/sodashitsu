import {afterEach,describe,expect,it,vi} from 'vitest';
import {NativeUsage,nativeUsage} from './native-usage';
import type {UsageReading} from '../src/agent-usage';
const pane={workspace_id:'w',pane_id:'p',run_id:'r'},source={kind:'codex' as const,session_id:'a'};
const reading={version:1,...pane,status:'recorded',partial:false,usage:{engine:'codex',basis:'cumulative',model:null,tokens:{input:1,output:2,cache_read:0,cache_write:0,reasoning:1,total:3},breakdown:null,context:{tokens:4,window:null},updated_at:null}} as const satisfies UsageReading;
afterEach(()=>vi.useRealTimers());
describe('native usage owner',()=>{
 it('preserves total, missing clock and unknown context window',()=>{const usage=nativeUsage(reading)!;expect(usage.tokens.total).toBe(3);expect(usage.updatedAt).toBeUndefined();expect(usage.contextTokens).toBe(4);expect(usage.contextUsedPct).toBeUndefined();});
 it('keeps missing child-file counts, AIC and zero premium requests',()=>{
  const tokens=reading.usage.tokens;
  const claude={...reading,usage:{...reading.usage,engine:'claude',basis:'transcript',context:null,breakdown:{main:tokens,subagents:{...tokens,files:null}}}} as UsageReading;
  expect(nativeUsage(claude)?.breakdown?.subagents.files).toBeUndefined();
  const copilot={...reading,scanning:true,updates_stopped:false,usage:{...reading.usage,engine:'copilot',basis:'transcript',credits:{unit:'aic',amount:0.25},premium_requests:0}} as UsageReading;
  expect(nativeUsage(copilot)).toMatchObject({credits:{unit:'aic',amount:0.25},premiumRequests:0,scanning:true,updatesStopped:false});
 });
 it('rejects an old source result after ABA and starts a replacement only after settlement',async()=>{
  vi.useFakeTimers();const pending:Array<(v:UsageReading)=>void>=[];const read=vi.fn(()=>new Promise<UsageReading>(resolve=>pending.push(resolve)));let epoch=0;
  const replace=vi.fn(),owner=new NativeUsage({client:{connectionId:'c',readAgentUsage:read},resolve:()=>{const captured=epoch;return {pane,source,current:()=>captured===epoch};},demand:()=>{},replace,fail:vi.fn()});
  owner.setDemand(['p','p'],true);expect(read).toHaveBeenCalledTimes(1);epoch++;owner.invalidate('p');epoch++;owner.invalidate('p');expect(read).toHaveBeenCalledTimes(1);
  pending[0]!(reading);for(let i=0;i<8;i++)await Promise.resolve();
  expect(replace.mock.calls.some(([,usage])=>usage?.tokens?.total===3)).toBe(false);expect(read).toHaveBeenCalledTimes(2);
  pending[1]!(reading);for(let i=0;i<8;i++)await Promise.resolve();expect(replace.mock.calls.some(([,usage])=>usage?.tokens?.total===3)).toBe(true);owner.close();
 });
 it('stops dispatch and rejects the pending result while hidden',async()=>{
  vi.useFakeTimers();let finish!:(v:UsageReading)=>void;const read=vi.fn(()=>new Promise<UsageReading>(resolve=>{finish=resolve;}));
  const replace=vi.fn(),owner=new NativeUsage({client:{connectionId:'c',readAgentUsage:read},resolve:()=>({pane,source,current:()=>true}),demand:()=>{},replace,fail:vi.fn()});
  owner.setDemand(['p'],true);owner.setDemand(['p'],false);finish(reading);for(let i=0;i<8;i++)await Promise.resolve();await vi.advanceTimersByTimeAsync(3000);
  expect(read).toHaveBeenCalledTimes(1);expect(replace.mock.calls.some(([,usage])=>usage?.tokens?.total===3)).toBe(false);
 });
 it('discards a reply from the previous physical connection',async()=>{
  vi.useFakeTimers();let finish!:(v:UsageReading)=>void;const read=vi.fn(()=>new Promise<UsageReading>(resolve=>{finish=resolve;}));const client={connectionId:'old',readAgentUsage:read};
  const replace=vi.fn(),owner=new NativeUsage({client,resolve:()=>({pane,source,current:()=>true}),demand:()=>{},replace,fail:vi.fn()});
  owner.setDemand(['p'],true);client.connectionId='new';finish(reading);for(let i=0;i<8;i++)await Promise.resolve();
  expect(replace.mock.calls.some(([,usage])=>usage?.tokens?.total===3)).toBe(false);owner.close();
 });
 it('marks current read failure and recovers on the next successful read',async()=>{
  vi.useFakeTimers();const read=vi.fn().mockRejectedValueOnce(new Error('unavailable')).mockResolvedValueOnce(reading),fail=vi.fn(),replace=vi.fn();
  const owner=new NativeUsage({client:{connectionId:'c',readAgentUsage:read},resolve:()=>({pane,source,current:()=>true}),demand:()=>{},replace,fail});
  owner.setDemand(['p'],true);for(let i=0;i<8;i++)await Promise.resolve();expect(fail).toHaveBeenCalledExactlyOnceWith('p');
  await vi.advanceTimersByTimeAsync(1000);for(let i=0;i<8;i++)await Promise.resolve();expect(replace.mock.calls.some(([,usage])=>usage?.tokens?.total===3)).toBe(true);owner.close();
 });
});

it('reads accounts without panes and discards a late reply after closing demand',async()=>{
 vi.useFakeTimers();let finish!:(v:import('../src/agent-usage-accounts').AccountSnapshot)=>void;
 const readAccounts=vi.fn(()=>new Promise<import('../src/agent-usage-accounts').AccountSnapshot>(resolve=>{finish=resolve;})),replaceAccounts=vi.fn();
 const owner=new NativeUsage({client:{connectionId:'c',readAgentUsage:vi.fn()},resolve:()=>null,demand:()=>{},replace:()=>{},fail:()=>{},readAccounts,replaceAccounts});
 owner.setDemand([],true,true);expect(readAccounts).toHaveBeenCalledTimes(1);owner.setDemand([],false,true);
 finish({accounts:[],partial:false,scanning:false,observed_at_ms:10});for(let i=0;i<8;i++)await Promise.resolve();await vi.advanceTimersByTimeAsync(3000);
 expect(replaceAccounts).not.toHaveBeenCalled();expect(readAccounts).toHaveBeenCalledTimes(1);
});
it('serializes pane and account reads on the same physical owner',async()=>{
 vi.useFakeTimers();let finish!:(v:UsageReading)=>void;const read=vi.fn(()=>new Promise<UsageReading>(r=>{finish=r;}));
 const readAccounts=vi.fn(async()=>({accounts:[],partial:false,scanning:false,observed_at_ms:10})),replaceAccounts=vi.fn();
 const owner=new NativeUsage({client:{connectionId:'c',readAgentUsage:read},resolve:()=>({pane,source,current:()=>true}),demand:()=>{},replace:()=>{},fail:()=>{},readAccounts,replaceAccounts});
 owner.setDemand(['p'],true,true);expect(readAccounts).not.toHaveBeenCalled();finish(reading);for(let i=0;i<8;i++)await Promise.resolve();
 await vi.advanceTimersByTimeAsync(1000);expect(readAccounts).toHaveBeenCalledTimes(1);expect(replaceAccounts).toHaveBeenCalledTimes(1);owner.close();
});

it('projects AGY provenance without Copilot context or credits',()=>{const value={...reading,scanning:false,updates_stopped:false,usage:{...reading.usage,engine:'agy',basis:'transcript',context:null}} as UsageReading;expect(nativeUsage(value)).toMatchObject({kind:'agy',source:'agy-transcript'});expect(nativeUsage(value)?.contextTokens).toBeUndefined();expect(nativeUsage(value)?.credits).toBeUndefined();});

it('projects Muse source without credits or context',()=>{const v={...reading,scanning:false,updates_stopped:false,usage:{...reading.usage,engine:'muse',basis:'transcript',context:null}} as UsageReading;expect(nativeUsage(v)).toMatchObject({kind:'muse',source:'muse-events'});expect(nativeUsage(v)?.contextTokens).toBeUndefined();expect(nativeUsage(v)?.credits).toBeUndefined();});

it('projects Grok reported cost and Cursor hook effort without inventing tokens',()=>{
 const grok={...reading,usage:{...reading.usage,engine:'grok',model:null,context:null,updated_at:42,cost_usd:0.1,cost_partial:true}} as UsageReading;
 expect(nativeUsage(grok)).toMatchObject({source:'grok-usage',costUsd:0.1,costBasis:'reported',costAsOf:42,costPartial:true});
 const cursor={...reading,partial:true,usage:{...reading.usage,engine:'cursor',basis:'transcript',source:'hook',context:null,tokens:null,model:'モデル',effort:'high',updated_at:42}} as UsageReading;
 expect(nativeUsage(cursor)).toMatchObject({source:'hook',tokens:{basis:'transcript'},reasoningEffort:'high',executionSettings:{reasoningEffort:{value:'high',source:'hook',basis:'hook',observedAt:42}}});
 expect(nativeUsage(cursor)?.tokens.total).toBeUndefined();
});
