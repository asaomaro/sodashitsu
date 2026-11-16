import {describe,it,expect} from 'vitest';
import {FocusBudget} from '../src/display-focus';
const P='11111111-1111-4111-8111-111111111111',Q='22222222-2222-4222-8222-222222222222';
describe('bounded monotonic pane focus policy',()=>{
 it('closes on the third attempt in 60 seconds and retains a full five-minute cooldown',()=>{
  let now=0;const budget=new FocusBudget(()=>now);expect(budget.strike(P)).toBe(false);now=1000;expect(budget.strike(P)).toBe(false);now=59999;expect(budget.strike(P)).toBe(true);
  now=359998;expect(budget.blocked(P)).toBe(true);expect(budget.strike(P)).toBe(true);now=359999;expect(budget.blocked(P)).toBe(false);expect(budget.strike(P)).toBe(false);
 });
 it('expires attempts at the exact rolling boundary and keeps distinct panes separate',()=>{
  let now=0;const budget=new FocusBudget(()=>now);budget.strike(P);budget.strike(Q);now=60000;expect(budget.strike(P)).toBe(false);expect(budget.strike(P)).toBe(false);expect(budget.blocked(Q)).toBe(false);expect(budget.strike(P)).toBe(true);expect(budget.blocked(Q)).toBe(false);
 });
 it('fails closed on history overflow instead of evicting a current cooldown and recovers after expiry',()=>{
  let now=0;const budget=new FocusBudget(()=>now);for(let i=0;i<64;i++){const pane=String(i).padStart(8,'0')+'-1111-4111-8111-111111111111';budget.strike(pane);}
  expect(budget.strike(P)).toBe(true);expect(budget.blocked(Q)).toBe(true);now=300000;expect(budget.blocked(Q)).toBe(false);expect(budget.strike(Q)).toBe(false);
 });
});
