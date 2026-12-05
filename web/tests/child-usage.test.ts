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
