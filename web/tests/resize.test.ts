import { expect,it } from 'vitest';
import { ResizeScheduler } from '../src/resize';
import { P,R,W } from './fixtures';
const Q='66666666-6666-4666-8666-666666666666';
const tick=async()=>{for(let i=0;i<20;i++)await Promise.resolve();};
it('bounds total resize requests to two, serializes each pane, and keeps its latest unsent size',async()=>{
 const sent:{pane:string;run:string;size:number[];resolve:()=>void}[]=[];
 const scheduler=new ResizeScheduler((pane,run,...size)=>new Promise<void>(resolve=>sent.push({pane,run,size,resolve})),()=>{});
 scheduler.view(new Map([[P,R],[Q,R],[W,R]]),0);
 scheduler.resize(P,R,{size:[10,2,100,20],snapshotGrid:[10,2]});scheduler.resize(P,R,{size:[11,2,110,20],snapshotGrid:[11,2]});scheduler.resize(P,R,{size:[12,2,120,20],snapshotGrid:[12,2]});
 scheduler.resize(Q,R,{size:[20,2,200,20],snapshotGrid:[20,2]});scheduler.resize(W,R,{size:[30,2,300,20],snapshotGrid:[30,2]});
 expect(sent.map(v=>v.pane)).toEqual([P,Q]);sent[0]!.resolve();await tick();
 expect(sent.at(-1)).toMatchObject({pane:P,size:[12,2,120,20]});expect(sent).toHaveLength(3);
 sent[1]!.resolve();await tick();expect(sent.at(-1)!.pane).toBe(W);
 for(const item of sent)item.resolve();await tick();scheduler.dispose();
});
it('drops hidden and old-run unsent jobs, retaining accepted owner when the UUID returns',async()=>{
 const sent:{pane:string;run:string;resolve:()=>void}[]=[],errors:unknown[]=[];
 const scheduler=new ResizeScheduler((pane,run)=>new Promise<void>(resolve=>sent.push({pane,run,resolve})),e=>errors.push(e));
 scheduler.view(new Map([[P,R],[Q,R],[W,R]]),0);
 scheduler.resize(P,R,{size:[10,2,100,20],snapshotGrid:[10,2]});scheduler.resize(Q,R,{size:[20,2,200,20],snapshotGrid:[20,2]});scheduler.resize(W,R,{size:[30,2,300,20],snapshotGrid:[30,2]});
 scheduler.view(new Map([[P,Q],[Q,R]]),0);scheduler.resize(P,R,{size:[11,2,110,20],snapshotGrid:[11,2]});scheduler.resize(P,Q,{size:[12,2,120,20],snapshotGrid:[12,2]});
 sent[0]!.resolve();await tick();expect(sent.at(-1)).toMatchObject({pane:P,run:Q});expect(sent.some(v=>v.pane===W)).toBe(false);
 scheduler.dispose();for(const item of sent)item.resolve();await tick();expect(errors).toEqual([]);
});
it('observes an accepted failure once and never retries it automatically',async()=>{
 let count=0;const errors:unknown[]=[];
 const scheduler=new ResizeScheduler(async()=>{count++;throw new Error('unknown');},e=>errors.push(e));
 scheduler.view(new Map([[P,R]]),0);scheduler.resize(P,R,{size:[10,2,100,20],snapshotGrid:[10,2]});await tick();
 expect(count).toBe(1);expect(errors).toHaveLength(1);scheduler.dispose();
});
it.each(['hidden','new-run'])('reports the original accepted resize failure after its owner becomes %s',async(change)=>{
 const failure=new Error('outcome_unknown'),errors:{error:unknown;pane:string;run:string}[]=[],sent:{pane:string;run:string;resolve:()=>void;reject:(error:unknown)=>void}[]=[];
 const scheduler=new ResizeScheduler((pane,run)=>new Promise<void>((resolve,reject)=>sent.push({pane,run,resolve,reject})),(error,pane,run)=>errors.push({error,pane,run}));
 scheduler.view(new Map([[P,R]]),0);scheduler.resize(P,R,{size:[10,2,100,20],snapshotGrid:[10,2]});scheduler.resize(P,R,{size:[11,2,110,20],snapshotGrid:[11,2]});
 scheduler.view(change==='hidden'?new Map():new Map([[P,W]]),0);if(change==='new-run')scheduler.resize(P,W,{size:[12,2,120,20],snapshotGrid:[12,2]});
 sent[0]!.reject(failure);await tick();expect(errors).toEqual([{error:failure,pane:P,run:R}]);
 if(change==='hidden')expect(sent).toHaveLength(1);else{expect(sent).toHaveLength(2);expect(sent[1]).toMatchObject({pane:P,run:W});sent[1]!.resolve();await tick();expect(errors).toHaveLength(1);}
 scheduler.dispose();
});

it('deduplicates successes but preserves the latest desired value while another is active',async()=>{
 const sent:{size:number[];resolve:()=>void}[]=[];
 const scheduler=new ResizeScheduler((_p,_r,...size)=>new Promise<void>(resolve=>sent.push({size,resolve})),()=>{});
 const obs=(w:number,grid=10)=>({size:[10,2,w,20] as const,snapshotGrid:[grid,2] as const});
 scheduler.view(new Map([[P,R]]),1);scheduler.resize(P,R,obs(100));sent[0]!.resolve();await tick();
 scheduler.resize(P,R,obs(100));expect(sent).toHaveLength(1);
 scheduler.resize(P,R,obs(110));scheduler.resize(P,R,obs(100));sent[1]!.resolve();await tick();
 expect(sent[2]!.size).toEqual([10,2,100,20]);sent[2]!.resolve();await tick();
 scheduler.resize(P,R,obs(100,9));expect(sent).toHaveLength(4);sent[3]!.resolve();await tick();scheduler.dispose();
});
it('does not adopt an old connection result and retries on a new observation after failure',async()=>{
 const sent:{resolve:()=>void;reject:()=>void}[]=[];
 const scheduler=new ResizeScheduler(()=>new Promise<void>((resolve,reject)=>sent.push({resolve,reject:()=>reject(new Error('failed'))})),()=>{});
 const observation={size:[10,2,100,20] as const,snapshotGrid:[10,2] as const};
 scheduler.view(new Map([[P,R]]),1);scheduler.resize(P,R,observation);scheduler.view(new Map([[P,R]]),2);
 scheduler.resize(P,R,observation);sent[0]!.resolve();await tick();expect(sent).toHaveLength(2);
 sent[1]!.reject();await tick();scheduler.resize(P,R,observation);expect(sent).toHaveLength(3);sent[2]!.resolve();await tick();scheduler.dispose();
});
