import { describe, expect, it } from 'vitest';
import { GraphPaneOperations, GraphPaneRejected, receiptAdvances, type GraphPaneTransport } from '../src/graph-pane-operation';
import type { PaneAdd, PaneReceipt } from '../src/graph-pane';

const id='00000000-0000-4000-8000-000000000001';
const request:PaneAdd={boot_id:id,operation_id:id,workspace_id:id,tab_id:id,anchor_pane_id:id,target_stamp:'a'.repeat(64),name:'p',kind:'shell',agent_name:null,supervisor:null};
const failed:PaneReceipt={boot_id:id,operation_id:id,attempt:1,phase:'start_failed',location:{workspace_id:id,tab_id:id,pane_id:id,run_id:null},reason:'start_failed',name_result:null};
describe('graph pane operation ownership',()=>{
  it('retains an attempted unknown and does not retry mutation on readback',async()=>{
    let calls=0;
    const transport:GraphPaneTransport={add:async(_r,_c,attempted)=>{calls++;attempted();throw Error();},receipt:async()=>failed,continue:async()=>{throw Error();}};
    const owner=new GraphPaneOperations(transport,()=>{});
    await owner.add(request,()=>true); expect(owner.value?.unknown).toBe(true);
    await owner.refresh(()=>true); expect(owner.value?.receipt).toEqual(failed); expect(calls).toBe(1);
  });
  it('latches uncertain continue despite an old failure readback',async()=>{
    let calls=0;
    const transport:GraphPaneTransport={add:async(_r,_c,attempted)=>{attempted();return failed;},receipt:async()=>failed,continue:async(_r,_a,_c,attempted)=>{calls++;attempted();throw Error();}};
    const owner=new GraphPaneOperations(transport,()=>{});
    await owner.add(request,()=>true);await owner.continue(()=>true);await owner.refresh(()=>true);await owner.continue(()=>true);
    expect(calls).toBe(1); expect(owner.value?.uncertainAttempt).toBe(1);
  });
  it('unlocks only a correlated busy rejection',async()=>{
    let calls=0;
    const transport:GraphPaneTransport={add:async(_r,_c,attempted)=>{attempted();return failed;},receipt:async()=>failed,continue:async(_r,_a,_c,attempted)=>{calls++;attempted();throw new GraphPaneRejected('busy');}};
    const owner=new GraphPaneOperations(transport,()=>{});
    await owner.add(request,()=>true);await owner.continue(()=>true);await owner.continue(()=>true);
    expect(calls).toBe(2);expect(owner.value?.uncertainAttempt).toBeNull();
  });
  it('reports a new add that was not submitted while keeping the previous result',async()=>{
    let count=0;
    const transport:GraphPaneTransport={add:async(_r,_c,attempted)=>{if(count++===0){attempted();return failed;}throw Error('before send');},receipt:async()=>failed,continue:async()=>failed};
    const owner=new GraphPaneOperations(transport,()=>{});
    await owner.add(request,()=>true);
    const old=owner.value;
    const status=await owner.add({...request,operation_id:'00000000-0000-4000-8000-000000000002'},()=>true);
    expect(status).toBe('not_submitted');
    expect(owner.value).toBe(old);
  });
  it('reserves the owner while a new add waits to send, retaining the old result',async()=>{
    let calls=0, continues=0;
    let release!:()=>void;
    const gate=new Promise<void>(resolve=>{release=resolve;});
    const transport:GraphPaneTransport={
      add:async(_r,_c,attempted)=>{calls++;if(calls===1){attempted();return failed;}await gate;throw Error('cancelled before send');},
      receipt:async()=>failed,continue:async()=>{continues++;return failed;},
    };
    const owner=new GraphPaneOperations(transport,()=>{});
    await owner.add(request,()=>true);
    const old=owner.value;
    const waiting=owner.add({...request,operation_id:'00000000-0000-4000-8000-000000000002'},()=>true);
    const busyDuringWait=owner.value?.busy;
    const duplicate=owner.add({...request,operation_id:'00000000-0000-4000-8000-000000000003'},()=>true);
    await owner.continue(()=>true);
    const dispatched=calls, continued=continues;
    release(); await Promise.all([waiting,duplicate]);
    expect(busyDuringWait).toBe(true);
    expect(dispatched).toBe(2);
    expect(continued).toBe(0);
    expect(owner.value).toBe(old);
    expect(owner.value?.busy).toBe(false);
  });
  it('reserves an empty owner while the first add waits to send',async()=>{
    let calls=0, release!:()=>void;
    const gate=new Promise<void>(resolve=>{release=resolve;});
    const transport:GraphPaneTransport={add:async()=>{calls++;await gate;throw Error('before send');},receipt:async()=>failed,continue:async()=>failed};
    const owner=new GraphPaneOperations(transport,()=>{});
    const first=owner.add(request,()=>true);
    const second=owner.add(request,()=>true);
    const dispatched=calls;
    release();await Promise.all([first,second]);
    expect(dispatched).toBe(1);
    expect(owner.value).toBeNull();
  });
  it('does not release a new login reservation when the retired request finishes',async()=>{
    let calls=0, releaseOld!:()=>void, releaseNew!:()=>void;
    const oldGate=new Promise<void>(resolve=>{releaseOld=resolve;});
    const newGate=new Promise<void>(resolve=>{releaseNew=resolve;});
    const transport:GraphPaneTransport={add:async()=>{const index=++calls;await (index===1?oldGate:newGate);throw Error('before send');},receipt:async()=>failed,continue:async()=>failed};
    const owner=new GraphPaneOperations(transport,()=>{});
    const old=owner.add(request,()=>true);
    owner.clear();
    const current=owner.add(request,()=>true);
    releaseOld();await old;
    const duplicate=owner.add(request,()=>true);
    expect(calls).toBe(2);
    releaseNew();await Promise.all([current,duplicate]);
  });
  it('recovers the latest attempt when the first add reply was lost',async()=>{
    const latest:PaneReceipt={...failed,attempt:2,phase:'ready',location:{...failed.location!,run_id:id},reason:null};
    const transport:GraphPaneTransport={add:async(_r,_c,attempted)=>{attempted();throw Error('lost');},receipt:async()=>latest,continue:async()=>latest};
    const owner=new GraphPaneOperations(transport,()=>{});
    await owner.add(request,()=>true);await owner.refresh(()=>true);
    expect(owner.value?.receipt).toEqual(latest);
    expect(owner.value?.unknown).toBe(false);
  });
  it('adopts a later current attempt after another session continued twice',async()=>{
    const latest:PaneReceipt={...failed,attempt:3,phase:'ready',location:{...failed.location!,run_id:id},reason:null};
    const transport:GraphPaneTransport={add:async(_r,_c,attempted)=>{attempted();return failed;},receipt:async()=>latest,continue:async()=>latest};
    const owner=new GraphPaneOperations(transport,()=>{});
    await owner.add(request,()=>true);await owner.refresh(()=>true);
    expect(owner.value?.receipt).toEqual(latest);
  });
  it('never discards a known pane or regresses a terminal phase',()=>{
    expect(receiptAdvances(failed,{...failed,location:null})).toBe(false);
    expect(receiptAdvances(failed,{...failed,phase:'starting',reason:null})).toBe(false);
    expect(receiptAdvances(failed,{...failed,attempt:2,phase:'starting',reason:null})).toBe(true);
    expect(receiptAdvances(failed,{...failed,reason:'capacity'})).toBe(false);
    expect(receiptAdvances(failed,{...failed,operation_id:'00000000-0000-4000-8000-000000000002'})).toBe(false);
    const pending:PaneReceipt={...failed,phase:'supervision_failed',location:{...failed.location!,run_id:id},reason:'capacity',name_result:{status:'pending',name:'claude-1'}};
    expect(receiptAdvances(pending,{...pending,name_result:{status:'pending',name:null}})).toBe(false);
    const settled:PaneReceipt={...pending,name_result:{status:'bound',name:'claude-1',agent_id:id}};
    expect(receiptAdvances(settled,{...settled,attempt:3,location:{...settled.location!,run_id:'00000000-0000-4000-8000-000000000002'}})).toBe(false);
    expect(receiptAdvances(settled,{...settled,attempt:3,name_result:{status:'bound',name:'claude-2',agent_id:id}})).toBe(false);
    expect(receiptAdvances(settled,{...settled,attempt:3,phase:'ready',reason:null})).toBe(true);
  });
});
