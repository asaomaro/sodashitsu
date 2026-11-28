import { describe, expect, it, vi } from 'vitest';
import { LatestFileLookup, LatestProviderResponses } from '../src/terminal-file-link-controller';

describe('terminal file lookup ownership',()=>{
 it('waits for an aborted lookup to settle before starting the latest and discards its result',async()=>{
  const queue=new LatestFileLookup();let release!:()=>void;const gate=new Promise<void>(resolve=>{release=resolve;});
  const calls:string[]=[];let signal!:AbortSignal;
  const first=queue.run(async s=>{signal=s;calls.push('first');await gate;return 'old';});
  await Promise.resolve();
  const second=queue.run(async()=>{calls.push('second');return 'new';});
  expect(signal.aborted).toBe(true);expect(calls).toEqual(['first']);
  release();expect(await first).toBeUndefined();expect(await second).toBe('new');expect(calls).toEqual(['first','second']);
 });
 it('does not start a queued lookup invalidated by a newer request',async()=>{
  const queue=new LatestFileLookup();let release!:()=>void;const gate=new Promise<void>(resolve=>{release=resolve;});let middle=false;
  const first=queue.run(async()=>{await gate;return 1;});await Promise.resolve();
  const second=queue.run(async()=>{middle=true;return 2;});const third=queue.run(async()=>3);
  release();expect(await first).toBeUndefined();expect(await second).toBeUndefined();expect(await third).toBe(3);expect(middle).toBe(false);
 });
});

describe('xterm provider responses',()=>{
 it.each(['resolve','reject'] as const)('does not deliver an older %s after a newer result',async outcome=>{
  const provider=new LatestProviderResponses();let resolve!:(value:string)=>void,reject!:(reason:Error)=>void;
  const delayed=new Promise<string>((yes,no)=>{resolve=yes;reject=no;});const received:(string|undefined)[]=[];
  provider.provide(value=>received.push(value),()=>delayed);await Promise.resolve();
  provider.provide(value=>received.push(value),async()=> 'new');
  await vi.waitFor(()=>expect(received).toEqual(['new']));
  if(outcome==='resolve')resolve('old');else reject(new Error('aborted'));
  await new Promise(resolve=>setTimeout(resolve,0));expect(received).toEqual(['new']);
 });
 it('suppresses an answer invalidated by a paint or close',async()=>{
  const provider=new LatestProviderResponses();let resolve!:(value:string)=>void;const delayed=new Promise<string>(yes=>{resolve=yes;});
  const received:(string|undefined)[]=[];provider.provide(value=>received.push(value),()=>delayed);await Promise.resolve();provider.invalidate();resolve('old');
  await new Promise(resolve=>setTimeout(resolve,0));expect(received).toEqual([]);
 });
});
