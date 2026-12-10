import { describe, expect, it } from 'vitest';
import { insightParams, usageInsights } from '../src/usage-insights';
const params=insightParams({from:'2026-01-01',to:'2026-01-30',timezone:'UTC'});
const group={key:'total',label:'total',input:0,output:0,cache_read:0,cache_write:0,total:0,calls:0,tools:0,errors:0,known_results:0};
const wire={version:1,from:params.from,to:params.to,timezone:'UTC',as_of_ms:1,partial:false,collecting:false,retained_from:'2025-01-01',unsupported_kinds:['muse','agy'],activity:{started:0,completed:0,aborted:0,failed:0},totals:group,previous:group,by_day:[],by_day_role:[],previous_by_day:[],by_kind:[],by_model:[],by_project:[],by_account:[],by_role:[],by_hour:[],tools:[],sessions:[],coverage:[],options:{kinds:[],models:[],projects:[],accounts:[]}};
describe('usage insights native wire',()=>{
 it('requires the same range, nullable filters and explicit unsupported kinds',()=>{
  expect(params).toEqual({from:'2026-01-01',to:'2026-01-30',timezone:'UTC',kind:null,model:null,project:null,account:null,role:null,session:null});
  expect(usageInsights(wire,params).unsupportedKinds).toEqual(['muse','agy']);
  expect(()=>usageInsights({...wire,from:'2026-01-02'},params)).toThrow();
  expect(()=>usageInsights({...wire,collecting:true,partial:false},params)).toThrow();
  expect(()=>usageInsights({...wire,activity:{...wire.activity,started:Number.MAX_SAFE_INTEGER+1}},params)).toThrow();
  expect(()=>usageInsights({...wire,extra:true},params)).toThrow();
  expect(()=>usageInsights({...wire,totals:{...group,label:'bad\u0085'}},params)).toThrow();
 });
 it('keeps only a supplied short session label and validates array bounds',()=>{
  const row={...group,key:'claude:hash:opaque',label:'f00dcafe',kind:'claude',parent:null,role:'main',project:'project',account:'settings',first_at:1,last_at:2};
  expect(usageInsights({...wire,sessions:[row]},params).sessions[0]?.label).toBe('f00dcafe');
  expect(()=>usageInsights({...wire,sessions:Array(501).fill(row)},params)).toThrow();
 });
});
