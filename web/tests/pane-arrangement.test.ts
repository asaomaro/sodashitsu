import { describe, expect, it } from 'vitest';
import { applied, begun, prepared, rejected, result, verified } from '../src/pane-arrangement';
import { C, P, R, T, W } from './fixtures';
const Q='88888888-8888-4888-8888-888888888888', S='99999999-9999-4999-8999-999999999999';
const X='aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa';
const hash=Array(32).fill(3), changed=Array(32).fill(4);
const screen={workspace_id:W,tab_id:T,selected_pane_id:P,layout_digest:hash,visible_runs:[{pane_id:P,run_id:R}],input:{pane_id:P,run_id:R},saved_focus:null};
const before={edit_connection_id:C,screen,observed_digest:hash};
const source={pane_id:P,label:'source',running:true,visible:true}, peer={pane_id:Q,label:null,running:false,visible:true};
const knownPeers=[peer,{pane_id:S,label:'survivor',running:true,visible:false}];
const intent={kind:'swap' as const,peer_id:Q};
const after={edit_connection_id:C,screen:{...screen,layout_digest:changed,saved_focus:{workspace_id:W,tab_id:T,pane_id:P}},observed_digest:changed};
const plan={before,intent,split_id:null,after,plan_digest:hash};
describe('pane arrangement wire',()=>{
 it('checks the screen, peer order, visibility and connection',()=>{
  const response={op:'begun',before,source,peers:[peer],boundary:null};
  expect(begun(response,screen,C,[P,Q],null).peers).toEqual([peer]);
  for(const wrong of [{...response,extra:true},{...response,peers:[peer,peer]},{...response,peers:[{...peer,running:true}]},{...response,before:{...before,edit_connection_id:S}},{...response,boundary:{split_id:S,axis:'right',ratio:2}}])expect(()=>begun(wrong,screen,C,[P,Q],null)).toThrow();
  expect(()=>begun(response,screen,C,[Q,P],P)).toThrow();
 });
 it('binds plans, split reservation, runs, input and applied witness',()=>{
  expect(prepared({op:'prepared',plan},before,intent,knownPeers)).toEqual(plan);
  for(const wrong of [{...plan,split_id:S},{...plan,after:{...after,screen:{...after.screen,input:null}}},{...plan,after:{...after,screen:{...after.screen,layout_digest:hash}}},{...plan,intent:{kind:'swap',peer_id:S}}])expect(()=>prepared({op:'prepared',plan:wrong},before,intent,knownPeers)).toThrow();
  applied({op:'applied',after},plan);expect(()=>applied({op:'applied',after:{...after,observed_digest:hash}},plan)).toThrow();
  verified({op:'verified'});expect(()=>verified({op:'verified',extra:true})).toThrow();
 });
 it('requires an edge move reservation and rejects malformed digests',()=>{
  const edge={kind:'move_edge' as const,peer_id:Q,edge:'left' as const};
  const move={...plan,intent:edge,split_id:S};
  expect(prepared({op:'prepared',plan:move},before,edge,knownPeers)).toEqual(move);
  expect(()=>prepared({op:'prepared',plan:{...move,split_id:null}},before,edge,knownPeers)).toThrow();
  expect(()=>prepared({op:'prepared',plan:{...move,plan_digest:Array(31).fill(0)}},before,edge,knownPeers)).toThrow();
 });
 it('allows newly visible surviving runs after replacement while excluding the peer',()=>{
  const hidden={...screen,visible_runs:[{pane_id:P,run_id:R}],input:{pane_id:P,run_id:R}};
  const old={...before,screen:hidden}; const replacement={kind:'replace' as const,peer_id:Q};
  const replacementAfter={...after,screen:{...after.screen,visible_runs:[{pane_id:P,run_id:R},{pane_id:S,run_id:Q}]}};
  const p={...plan,before:old,intent:replacement,after:replacementAfter};
  expect(prepared({op:'prepared',plan:p},old,replacement,knownPeers)).toEqual(p);
  expect(()=>prepared({op:'prepared',plan:{...p,after:{...replacementAfter,screen:{...replacementAfter.screen,visible_runs:[{pane_id:P,run_id:R},{pane_id:Q,run_id:S}]}}}},old,replacement,knownPeers)).toThrow();
 });
 it('rejects an unknown pane introduced by replacement',()=>{
  const replacement={kind:'replace' as const,peer_id:Q};
  const replacementAfter={...after,screen:{...after.screen,visible_runs:[{pane_id:P,run_id:R},{pane_id:X,run_id:Q}]}};
  const p={...plan,intent:replacement,after:replacementAfter};
  expect(()=>prepared({op:'prepared',plan:p},before,replacement,knownPeers)).toThrow();
 });
 it('accepts only typed envelopes and matching rejection statuses',()=>{
  expect(result({status:'ok',result:{op:'verified'}})).toEqual({op:'verified'});
  expect(()=>result({status:'ok',result:{},extra:true})).toThrow();
  expect(rejected(409,{status:'rejected',code:'target_changed'})).toBe('target_changed');
  expect(rejected(400,{status:'rejected',code:'target_changed'})).toBeNull();
  expect(rejected(409,{status:'rejected',code:'target_changed',extra:true})).toBeNull();
 });
});
