import {describe,it,expect} from 'vitest';
import {displayReceiptDeadline,displayRows,displayTarget,sameDisplayFacts} from '../src/agent-display';
const target={workspace_id:'00000000-0000-4000-8000-000000000001',pane_id:'00000000-0000-4000-8000-000000000002',run_id:'00000000-0000-4000-8000-000000000003'};
const id='00000000-0000-4000-8000-000000000004';
const observed={...target,status:'observed',agent:{id,kind:'claude',state:'idle',since_ms:10,completion_seq:2,seen_seq:1},observed_at_ms:100,expires_at_ms:5100};
describe('agent display wire',()=>{
 it('keeps unknown, confirmed absence and exact observed counters',()=>{
  expect(displayRows([{...target,status:'unknown',agent:null}],[target])[0]?.status).toBe('unknown');
  expect(displayRows([{...target,status:'absent',agent:null}],[target])[0]?.status).toBe('absent');
  expect(displayRows([observed],[target])).toEqual([observed]);
 });
 it('does not extend freshness when the wall clock moves backwards',()=>{
  const first=displayReceiptDeadline(6000,1000,100);
  expect(first).toBe(5100);
  expect(displayReceiptDeadline(6000,0,200,first)).toBe(first);
  expect(displayReceiptDeadline(6000,5900,200,first)).toBe(300);
 });
 it('compares visible facts while ignoring freshness-only updates',()=>{
  const row=displayRows([observed],[target])[0]!;
  const newer=displayRows([{...observed,observed_at_ms:200,expires_at_ms:5200}],[target])[0]!;
  expect(sameDisplayFacts(row,newer)).toBe(true);
  for(const agent of [{...observed.agent,completion_seq:3},{...observed.agent,seen_seq:2},{...observed.agent,state:'working'},{...observed.agent,name:'named'},{...observed.agent,since_ms:11}]) {
   const changed=displayRows([{...observed,agent}],[target])[0]!;
   expect(sameDisplayFacts(row,changed)).toBe(false);
  }
  expect(sameDisplayFacts(row,undefined)).toBe(false);
  expect(sameDisplayFacts(row,displayRows([{...target,status:'unknown',agent:null}],[target])[0])).toBe(false);
  expect(sameDisplayFacts(undefined,undefined)).toBe(true);
 });
 it('rejects stale target, invented rows and invalid freshness or counts',()=>{
  for(const row of [{...observed,run_id:id},{...observed,expires_at_ms:5101},{...observed,agent:{...observed.agent,seen_seq:3}},{...observed,agent:null},{...observed,extra:true}])expect(()=>displayRows([row],[target])).toThrow();
  expect(()=>displayRows([observed,observed],[target,target])).toThrow();
  expect(()=>displayTarget({...target,run_id:target.pane_id})).toThrow();
 });
});
