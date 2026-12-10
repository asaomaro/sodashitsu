import { describe, expect, it, vi } from 'vitest';
import { AskController } from '../adopted/packages/web/src/ask/AskController';
import type { QuestionPort } from '../src/question-screen';
import type { QuestionSummary } from '../src/pane-questions';
import { OperationError } from '../src/client';
const row:QuestionSummary={id:'00000000-0000-4000-8000-000000000001',origin:{workspace_id:'00000000-0000-4000-8000-000000000002',tab_id:'00000000-0000-4000-8000-000000000003',pane_id:'00000000-0000-4000-8000-000000000004',run_id:'00000000-0000-4000-8000-000000000005',workspace_label:'w',tab_label:'t',pane_label:null}};
const pending={question:row,form:{title:'question',questions:[{id:'x',label:'text',type:'text' as const,required:false}]}};
const flush=async()=>{for(let i=0;i<8;i++)await Promise.resolve();};
function setup() {
  const store={queue:[] as any[],replaceAll(rows:any[]){this.queue=[...rows]},remove(id:string){this.queue=this.queue.filter(x=>x.askId!==id)},clear(){this.queue=[]}};
  const port={subscribeQuestions:vi.fn(async()=>[row]),listQuestions:vi.fn(async()=>[row]),readQuestion:vi.fn(async()=>pending),readQuestionMedia:vi.fn(),respondQuestion:vi.fn(async (..._args:any[])=>{})};
  const controller=new AskController({port:port as unknown as QuestionPort,store:store as never,toast:vi.fn()});
  return {store,port,controller};
}
describe('adopted native ask lifecycle',()=>{
  it('retains hydrated entry across changed lists',async()=>{
    const f=setup();f.controller.onOpened();await flush();const first=f.store.queue[0];expect(first).toBeDefined();
    f.controller.onChanged();await flush();expect(f.store.queue[0]).toBe(first);expect(f.port.readQuestion).toHaveBeenCalledTimes(1);
  });
  it('does not restore old reads after teardown',async()=>{
    const f=setup();let finish!:(x:typeof pending)=>void;f.port.readQuestion.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));
    f.controller.onOpened();await flush();f.controller.onClosed();finish(pending);await flush();expect(f.store.queue).toEqual([]);
  });
  it('keeps a known accepted answer when its own list removal arrives first',async()=>{
    const f=setup();let finish!:()=>void;f.port.respondQuestion.mockImplementationOnce(async (_entry:any,_body:any,scope:any)=>{scope.sent();await new Promise<void>(resolve=>{finish=resolve;});});
    f.controller.onOpened();await flush();const result=f.controller.answer(row.id,{answers:{x:'ok'}},{},()=>true);await flush();
    f.port.listQuestions.mockResolvedValueOnce([]);f.controller.onChanged();await flush();finish();expect(await result).toBe('accepted');expect(f.port.respondQuestion).toHaveBeenCalledTimes(1);
  });
  it('reads large media using three-byte aligned nonfinal chunks',async()=>{
    const f=setup(); const bytes=new TextEncoder().encode('x'.repeat(524288)+'あ');
    const withMedia={...pending,presentation:{choices:[],views:[{title:'view',media:0}],media:[{id:0,kind:'text' as const,mime:'text/plain; charset=utf-8',bytes:bytes.length}],warnings:0}};
    f.port.readQuestion.mockResolvedValueOnce(withMedia);
    f.port.readQuestionMedia.mockImplementation(async (_p:any,_m:number,offset:number)=>bytes.slice(offset,offset+524288));
    f.controller.onOpened();await flush();await flush();
    expect(f.port.readQuestionMedia.mock.calls.map((v:any[])=>v[2])).toEqual([0,524286]);
    expect(f.store.queue[0].resolved.views[0].text).toBe(new TextDecoder().decode(bytes));
  });
  it('switches an unsent answer to one cancel without sending the answer',async()=>{
    const f=setup();let release!:()=>void;
    f.port.respondQuestion.mockImplementationOnce(async (_entry:any,_body:any,scope:any)=>{
      await new Promise<void>(resolve=>{release=resolve;});
      if(!scope.current())throw new Error('stale'); scope.sent();
    }).mockImplementationOnce(async (_entry:any,_body:any,scope:any)=>{scope.sent();});
    f.controller.onOpened();await flush();
    const answering=f.controller.answer(row.id,{answers:{x:'draft'}},{},()=>true);await flush();
    await f.controller.cancel(row.id);release();await answering;
    expect(f.port.respondQuestion).toHaveBeenCalledTimes(2);
    expect(f.port.respondQuestion.mock.calls[1]![1]).toBeUndefined();
  });
  it('holds a tombstone for an unknown result until the row actually disappears',async()=>{
    const f=setup();
    f.port.respondQuestion.mockImplementationOnce(async (_p:any,_v:any,scope:any)=>{scope.sent();throw new OperationError('outcome_unknown');});
    f.controller.onOpened();await flush();expect(await f.controller.answer(row.id,{answers:{x:'draft'}},{})).toBe('unknown');
    f.controller.onChanged();await flush();expect(f.port.readQuestion).toHaveBeenCalledTimes(1);expect(f.store.queue).toEqual([]);
    f.port.listQuestions.mockResolvedValueOnce([]);f.controller.onChanged();await flush();
    f.controller.onChanged();await flush();expect(f.port.readQuestion).toHaveBeenCalledTimes(2);
  });
  it('does not send cancel or rehydrate after a media source expires',async()=>{
    const f=setup();
    const withMedia={...pending,presentation:{choices:[],views:[{title:'view',media:0}],media:[{id:0,kind:'text' as const,mime:'text/plain; charset=utf-8',bytes:1}],warnings:0}};
    f.port.readQuestion.mockResolvedValueOnce(withMedia);
    f.port.readQuestionMedia.mockRejectedValueOnce(new OperationError('run_changed'));
    f.controller.onOpened();await flush();await flush();
    expect(f.port.respondQuestion).not.toHaveBeenCalled();expect(f.port.readQuestion).toHaveBeenCalledTimes(1);expect(f.store.queue).toEqual([]);
  });
  it('leaves an outstanding mutation pending and permits retry after an unsent cancel failure',async()=>{
    const f=setup();let release!:()=>void;
    f.port.respondQuestion.mockImplementationOnce(async()=>{await new Promise<void>(resolve=>{release=resolve;});throw new Error('not sent');});
    f.controller.onOpened();await flush();const first=f.controller.cancel(row.id);await flush();
    expect(await f.controller.cancel(row.id)).toBe('pending');
    expect(await f.controller.answer(row.id,{answers:{x:'draft'}},{})).toBe('pending');
    release();expect(await first).toBe('retry');expect(f.store.queue).toHaveLength(1);
  });
});
