import { describe, expect, it } from 'vitest';
import { PaneTransferOperation } from '../src/pane-transfer-operation';
type Record = {stage:string;epoch:number;plan:string};
describe('pane transfer operation lifetime',()=>{
 it('locks duplicate apply synchronously and retains an uncertain send after close',()=>{
  const owner=new PaneTransferOperation<Record>(()=>{}), initial={stage:'confirm',epoch:1,plan:'p'};
  expect(owner.start(initial)).toBe(true);
  const sent=owner.reserve(initial,'confirm',{stage:'sending'})!;
  expect(owner.reserve(initial,'confirm',{stage:'sending'})).toBeUndefined();
  owner.close();expect(owner.current).toBe(sent);
  const unknown=owner.change(sent,{stage:'unknown'})!;
  expect(owner.start({stage:'confirm',epoch:2,plan:'new'})).toBe(false);
  expect(owner.reserve(unknown,'confirm',{stage:'sending'})).toBeUndefined();
  const verify=owner.reserve(unknown,'unknown',{stage:'checking',epoch:2})!;
  expect(verify.plan).toBe('p');expect(owner.reserve(unknown,'unknown',{stage:'checking'})).toBeUndefined();
 });
 it('ignores replies from an earlier stage or a cleared login',()=>{
  const owner=new PaneTransferOperation<Record>(()=>{}), original={stage:'confirm',epoch:1,plan:'p'};
  owner.start(original);const sent=owner.reserve(original,'confirm',{stage:'sending'})!;
  const unknown=owner.change(sent,{stage:'unknown'})!;
  expect(owner.change(sent,{stage:'done'})).toBeUndefined();
  const verify=owner.reserve(unknown,'unknown',{stage:'checking',epoch:2})!;
  owner.clear();expect(owner.change(verify,{stage:'done'})).toBeUndefined();
  const next={stage:'confirm',epoch:3,plan:'q'};expect(owner.start(next)).toBe(true);
  expect(owner.change(verify,{stage:'done'})).toBeUndefined();expect(owner.current).toBe(next);
 });
});
