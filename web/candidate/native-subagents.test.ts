import { expect, it, vi } from 'vitest';
import { NativeSubagents } from './native-subagents';
import type { SubagentOwner } from './native-subagents';
import type { SubagentSnapshot } from '../src/agent-subagents';
const pane = { workspace_id:'w',pane_id:'p',run_id:'r' };
const value: SubagentSnapshot = {report_revision:'44444444-4444-4444-8444-444444444444',count:0,agents:[],list_truncated:false,count_incomplete:false};
it('retires an observed old parent while retaining a single physical read', async () => {
  let owner: SubagentOwner = {pane,instance:'a',source:{kind:'claude',session_id:'s'},current:()=>owner.instance==='a'};
  let finish!: (v:SubagentSnapshot)=>void;
  const read = vi.fn(() => new Promise<SubagentSnapshot>(resolve => { finish=resolve; }));
  const replace = vi.fn(), demand = vi.fn();
  const subject = new NativeSubagents({ client:{connectionId:'connection',readAgentSubagents:read,readCodexSubagents:vi.fn()},resolve:()=>owner,demand,replace });
  subject.setDemand(['p'],true);
  owner = {pane,instance:'b',source:{kind:'claude',session_id:'s'},current:()=>true}; subject.invalidate('p');
  expect(read).toHaveBeenCalledTimes(1);
  finish(value); await Promise.resolve(); await Promise.resolve(); await Promise.resolve();
  expect(replace).not.toHaveBeenCalledWith('p','a',value);
  expect(read).toHaveBeenCalledTimes(2);
  subject.close();
});

it('routes a provider to the record reader and retires a late reply',async()=>{
 let current=true,finish!:(v:import('../src/codex-children').CodexChildren)=>void;const read=vi.fn(()=>new Promise<import('../src/codex-children').CodexChildren>(resolve=>{finish=resolve;})),claude=vi.fn(),replace=vi.fn();
 const owner:SubagentOwner={pane,instance:'m',source:{kind:'muse',session_id:'01991c52-9c00-7000-8000-000000000001'},current:()=>current};
 const subject=new NativeSubagents({client:{connectionId:'connection',readAgentSubagents:claude,readCodexSubagents:read},resolve:()=>owner,demand:vi.fn(),replace});
 subject.setDemand(['p'],true);expect(read).toHaveBeenCalledTimes(1);expect(claude).not.toHaveBeenCalled();current=false;finish({provider:'muse',source:null,status:'pending',count:null,count_basis:null,agents:[],list_truncated:false,count_incomplete:true});await Promise.resolve();await Promise.resolve();await Promise.resolve();
 expect(replace).not.toHaveBeenCalledWith('p','m',expect.anything());subject.close();
});
