import { expect, it } from 'vitest';
import { childUsage } from '../src/child-usage';
const selection='11111111-1111-4111-8111-111111111111';
const usage={source:'transcript',consumption_scope:'self',basis:'transcript',observed_at_ms:null,tokens:{input:0,output:7,cache_read:null,cache_write:0,total:null,reasoning:null},context_tokens:null,context_window_tokens:null,partial:true,scanning:false};
const row={version:1,selection_id:selection,agent_id:'child',status:'ok',usage,reason:null,running:true};
it('preserves observed zero and omits unobserved cache, context and time',()=>{
  const value=childUsage(row,selection,'child').result.usage!;
  expect(value.tokens).toEqual({basis:'transcript',input:0,output:7,cacheWrite:0});
  expect(value.observedAt).toBeUndefined(); expect(value.contextTokens).toBeUndefined(); expect(value.partial).toBe(true);
});
it('rejects wrong selection, malformed numbers and inconsistent unavailable',()=>{
  expect(()=>childUsage({...row,agent_id:'other'},selection,'child')).toThrow();
  expect(()=>childUsage({...row,usage:{...usage,tokens:{...usage.tokens,input:-1}}},selection,'child')).toThrow();
  expect(()=>childUsage({...row,status:'unavailable'},selection,'child')).toThrow();
  expect(childUsage({...row,status:'unavailable',usage:null,reason:'未取得'},selection,'child').result).toEqual({status:'unavailable',reason:'未取得'});
});

it('keeps measured Codex totals and computes context percent only from observed values',()=>{
  const codex={...usage,source:'rollout',context_tokens:333,context_window_tokens:1000,tokens:{...usage.tokens,total:10,reasoning:2}};
  const value=childUsage({...row,usage:codex},selection,'child').result.usage!;
  expect(value).toMatchObject({source:'rollout',contextTokens:333,contextWindowTokens:1000,contextUsedPct:33.3,tokens:{total:10,reasoning:2}});
  expect(childUsage({...row,usage:{...codex,context_window_tokens:null}},selection,'child').result.usage?.contextUsedPct).toBeUndefined();
  expect(()=>childUsage({...row,usage:{...codex,context_window_tokens:0}},selection,'child')).toThrow();
});

it('preserves provider source and unknown input without inventing zero',()=>{
  for(const source of ['muse-events','agy-transcript']) {
    const provider={...usage,source,tokens:{...usage.tokens,input:null,output:0,cache_read:null}};
    const result=childUsage({...row,usage:provider},selection,'child').result.usage!;
    expect(result.source).toBe(source);expect(result.tokens).toEqual({basis:'transcript',output:0,cacheWrite:0});
    expect(result.tokens?.input).toBeUndefined();
    expect(()=>childUsage({...row,usage:provider},'22222222-2222-4222-8222-222222222222','child')).toThrow();
  }
});
it('rejects missing input, unknown source and missing selection',()=>{
  const missing:Partial<typeof usage.tokens>={...usage.tokens};delete missing.input;
  expect(()=>childUsage({...row,usage:{...usage,tokens:missing}},selection,'child')).toThrow();
  expect(()=>childUsage({...row,usage:{...usage,source:'unknown'}},selection,'child')).toThrow();
  expect(()=>childUsage({...row,selection_id:null},selection,'child')).toThrow();
});
it('accepts only reported Grok subtree cost and keeps independent partial cost',()=>{
  const grok={...usage,source:'grok-usage',consumption_scope:'subtree',basis:'cumulative',observed_at_ms:1,tokens:{input:85,output:20,cache_read:10,cache_write:5,total:120,reasoning:2},cost_usd:0.0123456789,cost_as_of_ms:1,cost_partial:true};
  expect(childUsage({...row,usage:grok},selection,'child').result.usage).toMatchObject({source:'grok-usage',consumptionScope:'subtree',costUsd:0.0123456789,costAsOf:1,costPartial:true,tokens:{total:120,basis:'cumulative'}});
  expect(()=>childUsage({...row,usage:{...grok,cost_usd:0}},selection,'child')).toThrow();
  const {cost_usd:_cost,cost_as_of_ms:_at,...noCost}=grok;
  expect(childUsage({...row,usage:noCost},selection,'child').result.usage?.costPartial).toBe(true);
  expect(()=>childUsage({...row,usage:{...noCost,cost_as_of_ms:1}},selection,'child')).toThrow();
});
it('accepts Cursor child saved context usage and rejects token or non-partial shapes',()=>{
  const cursor={source:'cursor-db',consumption_scope:'self',basis:'context',observed_at_ms:null,tokens:null,context_tokens:250,context_window_tokens:1000,partial:true,scanning:false};
  expect(childUsage({...row,usage:cursor},selection,'child').result.usage).toMatchObject({source:'cursor-db',consumptionScope:'self',contextTokens:250,contextWindowTokens:1000,contextUsedPct:25,partial:true,scanning:false});
  expect(()=>childUsage({...row,usage:{...cursor,partial:false}},selection,'child')).toThrow();
  expect(()=>childUsage({...row,usage:{...cursor,tokens:usage.tokens}},selection,'child')).toThrow();
});
