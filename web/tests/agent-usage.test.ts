import {describe,it,expect} from 'vitest';
import {agentUsage} from '../src/agent-usage';
const target={workspace_id:'00000000-0000-4000-8000-000000000001',pane_id:'00000000-0000-4000-8000-000000000002',run_id:'00000000-0000-4000-8000-000000000003'};
const tokens={input:1,output:2,cache_read:3,cache_write:4,reasoning:null,total:10};
const base={version:1,...target,status:'recorded',partial:true,usage:{engine:'claude',basis:'transcript',model:null,tokens,breakdown:{main:tokens,subagents:{...tokens,files:null}},context:null,updated_at:null}};
describe('native usage',()=>{
 it('keeps missing record time and Claude file count',()=>expect(agentUsage(base,target).usage).toMatchObject({updated_at:null,breakdown:{subagents:{files:null}}}));
 it('keeps Copilot AIC and explicit zero premium with scan flags',()=>{const reading={...base,scanning:true,updates_stopped:false,usage:{...base.usage,engine:'copilot',basis:'transcript',breakdown:null,context:{tokens:9,window:null},credits:{unit:'aic',amount:0.125},premium_requests:0}};expect(agentUsage(reading,target)).toMatchObject({scanning:true,usage:{credits:{unit:'aic'},premium_requests:0}});});
 it('rejects malformed, wrong target, missing timestamp and invalid context',()=>{for(const value of [{...base,run_id:target.pane_id},{...base,usage:{...base.usage,updated_at:undefined}},{...base,usage:{...base.usage,context:{tokens:1,window:0}}},{...base,usage:{...base.usage,engine:'codex'}},{...base,status:'unreported'}])expect(()=>agentUsage(value,target)).toThrow();});
});

it('requires AGY transcript progress with null context and no credits',()=>{const usage={...base.usage,engine:'agy',breakdown:null,context:null};const value={...base,scanning:true,updates_stopped:false,usage};expect(agentUsage(value,target).usage?.engine).toBe('agy');for(const bad of [{...value,usage:{...usage,context:{tokens:1,window:null}}},{...value,usage:{...usage,credits:{unit:'aic',amount:1}}},{...base,usage}])expect(()=>agentUsage(bad,target)).toThrow();});

it('validates Muse transcript without context or credits',()=>{const usage={...base.usage,engine:'muse',breakdown:null,context:null};const value={...base,scanning:true,updates_stopped:false,usage};expect(agentUsage(value,target).usage?.engine).toBe('muse');for(const bad of [{...value,usage:{...usage,context:{tokens:1,window:null}}},{...value,usage:{...usage,credits:{unit:'aic',amount:1}}},{...base,usage}])expect(()=>agentUsage(bad,target)).toThrow();});

it('accepts Grok reported USD and Cursor metadata-only while rejecting false numeric claims',()=>{
 const grok={...base,usage:{engine:'grok',basis:'cumulative',model:null,tokens,breakdown:null,context:null,updated_at:1,cost_usd:0.1,cost_partial:true}};
 expect(agentUsage(grok,target).usage).toMatchObject({cost_usd:0.1,cost_partial:true});
 const cursor={...base,usage:{engine:'cursor',basis:'transcript',source:'hook',model:'モデル',effort:'high',tokens:null,breakdown:null,context:null,updated_at:1}};
 expect(agentUsage(cursor,target).usage).toMatchObject({tokens:null,source:'hook',effort:'high'});
 expect(()=>agentUsage({...cursor,partial:false},target)).toThrow();
 expect(()=>agentUsage({...grok,usage:{...grok.usage,cost_usd:0}},target)).toThrow();
 expect(()=>agentUsage({...cursor,usage:{...cursor.usage,tokens:{...tokens,total:11}}},target)).toThrow();
});
