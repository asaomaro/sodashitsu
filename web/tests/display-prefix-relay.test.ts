import { describe,it,expect } from 'vitest';
import { DEFAULT_KEYMAP } from '@sodashitsu/client-core';
import { PrefixRelay } from '../adopted/packages/web/src/display/prefixRelay';

describe('direct prefix relay',()=>{
 it('allows navigation but rejects structural actions and caps messages/actions',()=>{
  let now=0;const actions:string[]=[];
  const relay=new PrefixRelay({keymap:()=>DEFAULT_KEYMAP,run:a=>actions.push(a.type),now:()=>now,setTimeout:()=>0,clearTimeout:()=>{}});
  const key=(key:string)=>({key,code:`Key${key.toUpperCase()}`,ctrl:false,alt:false,shift:false,meta:false});
  for(let n=0;n<7;n++){relay.start();relay.key(key('n'));}
  expect(actions).toEqual(Array(5).fill('tabDelta'));
  now=1000;relay.start();relay.key(key('c'));expect(actions).toHaveLength(5);
  relay.dispose();
 });
 it('shares the finite message budget with direct activity across focus loss',()=>{
  let now=0;const relay=new PrefixRelay({keymap:()=>DEFAULT_KEYMAP,run:()=>{},now:()=>now,setTimeout:()=>0,clearTimeout:()=>{}});
  for(let n=0;n<30;n++)expect(relay.activity()).toBe(true);
  relay.dispose();expect(relay.activity()).toBe(false);
  now=1000;expect(relay.activity()).toBe(true);
 });
});
